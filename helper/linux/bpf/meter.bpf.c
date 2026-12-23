// Counts the bytes each process moves through TCP and UDP sockets, by remote
// address. These are payload bytes: packet headers and retransmissions are not
// in them.
//
// No headers on purpose, so building needs only clang. The kernel structures
// are declared with just the fields read here; their real offsets are filled in
// on the running kernel (CO-RE, from /sys/kernel/btf/vmlinux).

typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned int u32;
typedef unsigned long long u64;

#define SEC(name) __attribute__((section(name), used))
#define __uint(name, val) int(*name)[val]
#define __type(name, val) typeof(val) *name

#define BPF_MAP_TYPE_LRU_HASH 9
#define BPF_MAP_TYPE_RINGBUF 27
#define BPF_NOEXIST 1
#define AF_INET 2
#define AF_INET6 10
#define SOCK_STREAM 1
#define IPPROTO_TCP 6
#define MSG_PEEK 0x2
#define MSG_ERRQUEUE 0x2000

static void *(*bpf_map_lookup_elem)(void *map, const void *key) = (void *)1;
static long (*bpf_map_update_elem)(void *map, const void *key, const void *value,
                                   u64 flags) = (void *)2;
static u64 (*bpf_get_current_pid_tgid)(void) = (void *)14;
static long (*bpf_get_current_comm)(void *buf, u32 size) = (void *)16;
static long (*bpf_probe_read_kernel)(void *dst, u32 size, const void *src) = (void *)113;
static long (*bpf_ringbuf_output)(void *ringbuf, void *data, u64 size, u64 flags) = (void *)130;
static long (*bpf_get_func_ret)(void *ctx, u64 *value) = (void *)184;

#pragma clang attribute push(__attribute__((preserve_access_index)), apply_to = record)
struct in6_addr {
	u8 bytes[16];
};
struct sock_common {
	u32 skc_daddr;
	u16 skc_family;
	struct in6_addr skc_v6_daddr;
};
struct sock {
	struct sock_common __sk_common;
	u16 sk_type;
	u16 sk_protocol;
};
struct socket {
	struct sock *sk;
};
struct msghdr {
	void *msg_name;
};
#pragma clang attribute pop

// Keep in step with `RawKey` and `RawCount` in src/monitor.rs.
struct key {
	u32 pid;
	u16 family;
	u16 pad;
	u8 addr[16];
};

struct count {
	u64 up;
	u64 down;
	u8 comm[16];
};

struct {
	__uint(type, BPF_MAP_TYPE_LRU_HASH);
	__uint(max_entries, 16384);
	__type(key, struct key);
	__type(value, struct count);
} counts SEC(".maps");

// Tells the program that a new (process, address) pair appeared, so it can look
// up the executable while the process is still alive.
struct {
	__uint(type, BPF_MAP_TYPE_RINGBUF);
	__uint(max_entries, 1 << 18);
} new_keys SEC(".maps");

static __attribute__((always_inline)) void sock_address(struct sock *sk, struct key *k)
{
	k->family = sk->__sk_common.skc_family;
	if (k->family == AF_INET) {
		u32 daddr = sk->__sk_common.skc_daddr;
		__builtin_memcpy(k->addr, &daddr, 4);
	} else if (k->family == AF_INET6) {
		bpf_probe_read_kernel(k->addr, 16, &sk->__sk_common.skc_v6_daddr);
	}
}

// The address given with one datagram, if there is one.
static __attribute__((always_inline)) int message_address(struct msghdr *msg, struct key *k)
{
	void *name = msg->msg_name;
	u16 family = 0;

	if (!name || bpf_probe_read_kernel(&family, sizeof(family), name))
		return 0;
	// struct sockaddr_in keeps the address at byte 4, sockaddr_in6 at byte 8.
	if (family == AF_INET)
		bpf_probe_read_kernel(k->addr, 4, (u8 *)name + 4);
	else if (family == AF_INET6)
		bpf_probe_read_kernel(k->addr, 16, (u8 *)name + 8);
	else
		return 0;
	k->family = family;
	return 1;
}

static __attribute__((always_inline)) void add(struct key *k, u64 up, u64 down)
{
	if (k->family != AF_INET && k->family != AF_INET6)
		return;
	k->pid = bpf_get_current_pid_tgid() >> 32;

	struct count *c = bpf_map_lookup_elem(&counts, k);
	if (!c) {
		struct count zero = {};
		bpf_get_current_comm(zero.comm, sizeof(zero.comm));
		if (!bpf_map_update_elem(&counts, k, &zero, BPF_NOEXIST))
			bpf_ringbuf_output(&new_keys, k, sizeof(*k), 0);
		c = bpf_map_lookup_elem(&counts, k);
		if (!c)
			return;
	}
	if (up)
		__sync_fetch_and_add(&c->up, up);
	if (down)
		__sync_fetch_and_add(&c->down, down);
}

// The return value is read with a helper because the number of arguments of
// these functions differs between kernel versions.
static __attribute__((always_inline)) int returned(void *ctx)
{
	u64 value = 0;
	if (bpf_get_func_ret(ctx, &value))
		return 0;
	return (int)value;
}

// TCP is counted at the socket layer, on a tracepoint. A compiler can copy
// tcp_sendmsg into its callers (CachyOS kernels, built with Clang LTO and
// AutoFDO, do), and a hook on the function then sees nothing. A tracepoint is
// part of every such copy. These two exist since Linux 6.3; older kernels use
// the function hooks further down.
static __attribute__((always_inline)) int tcp_socket(struct sock *sk, struct key *k)
{
	if (sk->sk_type != SOCK_STREAM || sk->sk_protocol != IPPROTO_TCP)
		return 0;
	sock_address(sk, k);
	return 1;
}

// (struct sock *sk, int ret, int flags)
SEC("tp_btf/sock_send_length")
int tcp_send_traced(u64 *ctx)
{
	int n = (int)ctx[1];
	struct key k = {};

	if (n > 0 && tcp_socket((struct sock *)ctx[0], &k))
		add(&k, n, 0);
	return 0;
}

SEC("tp_btf/sock_recv_length")
int tcp_recv_traced(u64 *ctx)
{
	int n = (int)ctx[1];
	int flags = (int)ctx[2];
	struct key k = {};

	if (n > 0 && !(flags & (MSG_PEEK | MSG_ERRQUEUE)) &&
	    tcp_socket((struct sock *)ctx[0], &k))
		add(&k, 0, n);
	return 0;
}

// (struct sock *sk, struct msghdr *msg, size_t size)
SEC("fexit/tcp_sendmsg")
int tcp_send(u64 *ctx)
{
	int n = returned(ctx);
	struct key k = {};

	if (n <= 0)
		return 0;
	sock_address((struct sock *)ctx[0], &k);
	add(&k, n, 0);
	return 0;
}

// (struct sock *sk, struct msghdr *msg, size_t len, int flags, ...)
SEC("fexit/tcp_recvmsg")
int tcp_recv(u64 *ctx)
{
	int flags = (int)ctx[3];
	int n = returned(ctx);
	struct key k = {};

	if (n <= 0 || (flags & (MSG_PEEK | MSG_ERRQUEUE)))
		return 0;
	sock_address((struct sock *)ctx[0], &k);
	add(&k, 0, n);
	return 0;
}

// Receiving with splice() does not go through tcp_recvmsg.
// (struct socket *sock, ...)
SEC("fexit/tcp_splice_read")
int tcp_splice(u64 *ctx)
{
	int n = returned(ctx);
	struct key k = {};

	if (n <= 0)
		return 0;
	sock_address(((struct socket *)ctx[0])->sk, &k);
	add(&k, 0, n);
	return 0;
}

// (struct sock *sk, struct msghdr *msg, size_t len)
SEC("fexit/udp_sendmsg")
int udp_send(u64 *ctx)
{
	struct msghdr *msg = (struct msghdr *)ctx[1];
	int n = returned(ctx);
	struct key k = {};

	if (n <= 0)
		return 0;
	if (!message_address(msg, &k))
		sock_address((struct sock *)ctx[0], &k);
	add(&k, n, 0);
	return 0;
}

SEC("fexit/udpv6_sendmsg")
int udp6_send(u64 *ctx)
{
	struct msghdr *msg = (struct msghdr *)ctx[1];
	int n = returned(ctx);
	struct key k = {};

	if (n <= 0)
		return 0;
	if (!message_address(msg, &k))
		sock_address((struct sock *)ctx[0], &k);
	// An IPv4 destination on an IPv6 socket is handed to udp_sendmsg, which
	// has already counted it.
	if (k.family == AF_INET)
		return 0;
	if (k.family == AF_INET6) {
		u64 high;
		u32 marker;
		__builtin_memcpy(&high, k.addr, 8);
		__builtin_memcpy(&marker, k.addr + 8, 4);
		if (!high && marker == 0xffff0000)
			return 0;
	}
	add(&k, n, 0);
	return 0;
}

// (struct sock *sk, struct msghdr *msg, size_t len, int flags, ...)
static __attribute__((always_inline)) int udp_received(u64 *ctx)
{
	struct msghdr *msg = (struct msghdr *)ctx[1];
	int flags = (int)ctx[3];
	int n = returned(ctx);
	struct key k = {};

	if (n <= 0 || (flags & (MSG_PEEK | MSG_ERRQUEUE)))
		return 0;
	if (!message_address(msg, &k))
		sock_address((struct sock *)ctx[0], &k);
	add(&k, 0, n);
	return 0;
}

SEC("fexit/udp_recvmsg")
int udp_recv(u64 *ctx)
{
	return udp_received(ctx);
}

SEC("fexit/udpv6_recvmsg")
int udp6_recv(u64 *ctx)
{
	return udp_received(ctx);
}

char LICENSE[] SEC("license") = "Dual MIT/GPL";
