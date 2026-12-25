import re, subprocess, sys, time
import xml.etree.ElementTree as ET
def adb(*a): return subprocess.run(["adb", *a], capture_output=True, text=True).stdout
def nodes():
    adb("shell", "uiautomator", "dump", "/sdcard/ui.xml")
    try: return list(ET.fromstring(adb("shell", "cat", "/sdcard/ui.xml")).iter("node"))
    except ET.ParseError: return []
def find(words):
    for n in nodes():
        if any(w in (n.get("text", ""), n.get("content-desc", "")) for w in words):
            x1, y1, x2, y2 = map(int, re.findall(r"\d+", n.get("bounds")))
            if y2 - y1 > 4: return (x1 + x2) // 2, (y1 + y2) // 2
def tap(word, swipes=30):
    for i in range(swipes):
        at = find([word])
        if at:
            adb("shell", "input", "tap", *map(str, at)); time.sleep(3); return
        adb("shell", "input", "swipe", "540", "1600", "540", "1200", "600"); time.sleep(2)
    print([n.get("text") for n in nodes() if n.get("text")])
    sys.exit(f"'{word}' is not on the screen")
def shot(name):
    open(name, "wb").write(subprocess.run(["adb", "exec-out", "screencap", "-p"], capture_output=True).stdout)

adb("install", sys.argv[1])
adb("shell", "pm", "grant", "com.lastgig.app", "android.permission.CAMERA")
adb("logcat", "-c")
adb("shell", "am", "start", "-W", "-n", "com.lastgig.app/.MainActivity")
time.sleep(20)
shot("1-open.png")
tap("Setup")
tap("Scan the code on the PC")
time.sleep(20)
shot("2-scan.png")
alive = bool(adb("shell", "pidof", "com.lastgig.app").strip())
print(adb("logcat", "-d", "-b", "crash")[-6000:])
log = adb("logcat", "-d")
print("\n".join(l for l in log.splitlines() if re.search("ComponentDiscovery|BarcodeScan|CameraX|Camera2CameraImpl.*OPEN|Could not instantiate", l))[-4000:])
still = find(["Cancel"])
print("RESULT alive=%s cancel_button=%s fatal=%s" % (alive, bool(still), "FATAL EXCEPTION" in log))
sys.exit(0 if alive and "FATAL EXCEPTION" not in log else 1)
