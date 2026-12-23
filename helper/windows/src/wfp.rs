//! Pausing with the Windows Filtering Platform.
//!
//! The session is "dynamic": Windows removes every filter the moment it is
//! closed, which includes this process ending in any way. So a helper that
//! stops, crashes or is killed lifts every pause.
//!
//! For each paused program, at the four "authorise a connection" layers, one
//! filter blocks it and a heavier one lets it reach home addresses.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::net::IpAddr;
use std::ptr::{null, null_mut};

use lastgig_helper_proto::{home_ranges, NotPaused};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::*;

use crate::filters::{has_path, same_path};
use crate::sys;

/// Names our sublayer.
const SUBLAYER: GUID = GUID::from_u128(0x7b1d5c1e_52a4_4b0e_9d8a_1f0c6a7e4b21);
const RPC_C_AUTHN_WINNT: u32 = 10;

struct Engine(HANDLE);

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: the handle from FwpmEngineOpen0, closed once.
        unsafe { FwpmEngineClose0(self.0) };
    }
}

/// The identifier the platform knows a program by.
struct AppId(*mut FWP_BYTE_BLOB);

impl AppId {
    fn of(path: &str) -> io::Result<Self> {
        let path = sys::wide(path);
        let mut blob = null_mut();
        // SAFETY: a terminated string; the result is freed on drop.
        check(unsafe { FwpmGetAppIdFromFileName0(path.as_ptr(), &mut blob) })?;
        Ok(Self(blob))
    }
}

impl Drop for AppId {
    fn drop(&mut self) {
        // SAFETY: allocated by the platform, freed once.
        unsafe { FwpmFreeMemory0((&raw mut self.0).cast()) };
    }
}

fn check(status: u32) -> io::Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

pub struct Pauser {
    engine: Engine,
    filters: Vec<u64>,
    /// What the filters in place were built from.
    built: (Vec<String>, BTreeSet<(IpAddr, u8)>),
    wanted: BTreeSet<String>,
    active: Vec<String>,
    failed: Vec<NotPaused>,
}

impl Pauser {
    pub fn start() -> io::Result<Self> {
        let name = sys::wide("Lastgig");
        // SAFETY: C structures for which zeroes are valid; the strings outlive
        // the calls.
        unsafe {
            let mut session: FWPM_SESSION0 = std::mem::zeroed();
            session.flags = FWPM_SESSION_FLAG_DYNAMIC;
            session.displayData.name = name.as_ptr().cast_mut();
            let mut handle = null_mut();
            check(FwpmEngineOpen0(
                null(),
                RPC_C_AUTHN_WINNT,
                null(),
                &session,
                &mut handle,
            ))?;
            let engine = Engine(handle);
            let mut sublayer: FWPM_SUBLAYER0 = std::mem::zeroed();
            sublayer.subLayerKey = SUBLAYER;
            sublayer.displayData.name = name.as_ptr().cast_mut();
            sublayer.weight = 0x100;
            check(FwpmSubLayerAdd0(engine.0, &sublayer, null_mut()))?;
            Ok(Self {
                engine,
                filters: Vec::new(),
                built: Default::default(),
                wanted: BTreeSet::new(),
                active: Vec::new(),
                failed: Vec::new(),
            })
        }
    }

    pub fn set(&mut self, apps: BTreeSet<String>) -> io::Result<()> {
        self.wanted = apps;
        self.refresh()
    }

    /// Rebuilds the filters if the programs or this computer's addresses
    /// changed. A program's path needs no watching: the filters follow the path,
    /// so an update in place stays paused.
    pub fn refresh(&mut self) -> io::Result<()> {
        let own = std::env::current_exe()?;
        let mut ids = BTreeMap::new();
        let mut failed = Vec::new();
        for app in &self.wanted {
            let reason = if !has_path(app) {
                "its path is not known".to_owned()
            } else if same_path(app, &own.to_string_lossy()) {
                "the helper does not pause itself".to_owned()
            } else {
                match AppId::of(app) {
                    Ok(id) => {
                        ids.insert(app.clone(), id);
                        continue;
                    }
                    Err(e) => format!("the program was not found: {e}"),
                }
            };
            failed.push(NotPaused {
                app_id: app.clone(),
                reason,
            });
        }
        let home: BTreeSet<_> = if ids.is_empty() {
            BTreeSet::new()
        } else {
            let locals: Vec<_> = sys::locals().with_prefixes().collect();
            home_ranges(&locals).into_iter().collect()
        };
        let want = (ids.keys().cloned().collect::<Vec<_>>(), home);
        if want != self.built {
            self.build(&ids, &want.1)?;
            self.built = want;
        }
        self.active.clone_from(&self.built.0);
        self.failed = failed;
        Ok(())
    }

    /// Swaps all filters in one transaction, so nothing slips through between.
    fn build(
        &mut self,
        ids: &BTreeMap<String, AppId>,
        home: &BTreeSet<(IpAddr, u8)>,
    ) -> io::Result<()> {
        // SAFETY: the engine is open.
        check(unsafe { FwpmTransactionBegin0(self.engine.0, 0) })?;
        let result = self.swap(ids, home);
        // SAFETY: ends the transaction just begun.
        let result = result.and_then(|new| {
            check(unsafe { FwpmTransactionCommit0(self.engine.0) })?;
            Ok(new)
        });
        match result {
            Ok(new) => {
                self.filters = new;
                Ok(())
            }
            Err(e) => {
                // SAFETY: as above.
                unsafe { FwpmTransactionAbort0(self.engine.0) };
                Err(e)
            }
        }
    }

    fn swap(
        &mut self,
        ids: &BTreeMap<String, AppId>,
        home: &BTreeSet<(IpAddr, u8)>,
    ) -> io::Result<Vec<u64>> {
        for &id in &self.filters {
            // SAFETY: an id this session added.
            check(unsafe { FwpmFilterDeleteById0(self.engine.0, id) })?;
        }
        let mut new = Vec::new();
        for id in ids.values() {
            for (layer, v6) in [
                (FWPM_LAYER_ALE_AUTH_CONNECT_V4, false),
                (FWPM_LAYER_ALE_AUTH_CONNECT_V6, true),
                (FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4, false),
                (FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6, true),
            ] {
                new.push(self.add(layer, id, FWP_ACTION_BLOCK, 1, &[])?);
                let ranges: Vec<(IpAddr, u8)> = home
                    .iter()
                    .copied()
                    .filter(|(ip, _)| ip.is_ipv6() == v6)
                    .collect();
                if !ranges.is_empty() {
                    new.push(self.add(layer, id, FWP_ACTION_PERMIT, 10, &ranges)?);
                }
            }
        }
        Ok(new)
    }

    /// One filter on a program, and on any of `ranges` if there are some.
    fn add(
        &self,
        layer: GUID,
        app: &AppId,
        action: u32,
        weight: u8,
        ranges: &[(IpAddr, u8)],
    ) -> io::Result<u64> {
        let mut v4 = Vec::with_capacity(ranges.len());
        let mut v6 = Vec::with_capacity(ranges.len());
        for &(ip, len) in ranges {
            match ip {
                IpAddr::V4(ip) => v4.push(FWP_V4_ADDR_AND_MASK {
                    addr: u32::from(ip),
                    mask: u32::MAX.checked_shl(32 - u32::from(len)).unwrap_or(0),
                }),
                IpAddr::V6(ip) => v6.push(FWP_V6_ADDR_AND_MASK {
                    addr: ip.octets(),
                    prefixLength: len,
                }),
            }
        }
        let name = sys::wide("Lastgig pause");
        // SAFETY: C structures for which zeroes are valid. Everything they point
        // to (name, app id, address lists, conditions) lives to the end of the
        // call.
        unsafe {
            let mut app_condition: FWPM_FILTER_CONDITION0 = std::mem::zeroed();
            app_condition.fieldKey = FWPM_CONDITION_ALE_APP_ID;
            app_condition.matchType = FWP_MATCH_EQUAL;
            app_condition.conditionValue.r#type = FWP_BYTE_BLOB_TYPE;
            app_condition.conditionValue.Anonymous.byteBlob = app.0;
            let mut conditions = vec![app_condition];
            // Conditions on the same field are alternatives.
            let mut address: FWPM_FILTER_CONDITION0 = std::mem::zeroed();
            address.fieldKey = FWPM_CONDITION_IP_REMOTE_ADDRESS;
            address.matchType = FWP_MATCH_EQUAL;
            for range in &mut v4 {
                address.conditionValue.r#type = FWP_V4_ADDR_MASK;
                address.conditionValue.Anonymous.v4AddrMask = range;
                conditions.push(address);
            }
            for range in &mut v6 {
                address.conditionValue.r#type = FWP_V6_ADDR_MASK;
                address.conditionValue.Anonymous.v6AddrMask = range;
                conditions.push(address);
            }
            let mut filter: FWPM_FILTER0 = std::mem::zeroed();
            filter.displayData.name = name.as_ptr().cast_mut();
            filter.layerKey = layer;
            filter.subLayerKey = SUBLAYER;
            filter.weight.r#type = FWP_UINT8;
            filter.weight.Anonymous.uint8 = weight;
            filter.numFilterConditions = conditions.len() as u32;
            filter.filterCondition = conditions.as_mut_ptr();
            filter.action.r#type = action;
            let mut id = 0;
            check(FwpmFilterAdd0(self.engine.0, &filter, null_mut(), &mut id))?;
            Ok(id)
        }
    }

    pub fn state(&self) -> (&[String], &[NotPaused]) {
        (&self.active, &self.failed)
    }
}
