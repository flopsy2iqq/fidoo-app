"""Plays the loader of the QK61 V2 for the app: a small USB drive that takes a file and goes away.

The drive is a gadget of the kernel, and the kernel plugs it into itself over usbip, so the app sees a USB device with
the numbers of the loader. Needs root. usage: loader.py <file that the app is going to put there>
"""
import pathlib
import socket
import subprocess
import sys
import time

SECTORS = 212
wanted = pathlib.Path(sys.argv[1]).read_bytes()
drive = pathlib.Path("drive.img").resolve()


def empty_drive() -> bytes:
    """FAT12 as the loader has it: clusters of 1024 bytes, two tables of one sector, 64 places for names."""
    boot = bytearray(512)
    boot[:3] = b"\xeb\x3c\x90"
    boot[3:11] = b"MSDOS5.0"
    boot[11:13] = (512).to_bytes(2, "little")
    boot[13] = 2
    boot[14:16] = (1).to_bytes(2, "little")
    boot[16] = 2
    boot[17:19] = (64).to_bytes(2, "little")
    boot[19:21] = SECTORS.to_bytes(2, "little")
    boot[21] = 0xF8
    boot[22:24] = (1).to_bytes(2, "little")
    boot[24:28] = b"\x01\x00\x01\x00"
    boot[36:39] = b"\x80\x00\x29"
    boot[39:43] = b"FIDO"
    boot[43:62] = b"NO NAME    FAT12   "
    boot[510:] = b"\x55\xaa"
    table = b"\xf8\xff\xff".ljust(512, b"\0")
    return (bytes(boot) + table * 2).ljust(SECTORS * 512, b"\0")


def files(image: bytes):
    """The files on the drive."""
    table, names, data = image[512:1024], image[1536:3584], 3584
    for at in range(0, len(names), 32):
        entry = names[at:at + 32]
        if entry[0] in (0, 0xE5) or entry[11] & 0x18:
            continue
        cluster, size, content = int.from_bytes(entry[26:28], "little"), int.from_bytes(entry[28:32], "little"), b""
        while 2 <= cluster < 0xFF0 and len(content) < size:
            content += image[data + (cluster - 2) * 1024:data + (cluster - 1) * 1024]
            pair = int.from_bytes(table[cluster * 3 // 2:cluster * 3 // 2 + 2], "little")
            cluster = pair >> 4 if cluster & 1 else pair & 0xFFF
        yield content[:size]


def run(*command: str):
    subprocess.run(command, check=True)


drive.write_bytes(empty_drive())
run("modprobe", "usbip-vudc")
run("modprobe", "vhci-hcd")
run("modprobe", "g_mass_storage", f"file={drive}", "removable=1", "idVendor=0x03eb", "idProduct=0x2045", "iSerialNumber=202302071805")
server = socket.create_server(("127.0.0.1", 0))
near = socket.create_connection(server.getsockname())
far, _ = server.accept()
time.sleep(1)
pathlib.Path("/sys/devices/platform/usbip-vudc.0/usbip_sockfd").write_text(str(far.fileno()))
HIGH_SPEED = 3
hub = pathlib.Path("/sys/devices/platform/vhci_hcd.0")
(hub / "attach").write_text(f"0 {near.fileno()} {1 << 16 | 2} {HIGH_SPEED}")
print("the loader is open", flush=True)
start = time.time()
while wanted not in files(drive.read_bytes()):
    if time.time() - start > 50:
        (hub / "detach").write_text("0")
        sys.exit("the file has not come: " + str([len(f) for f in files(drive.read_bytes())]))
    time.sleep(0.2)
print(f"the whole file is here after {time.time() - start:.1f} s", flush=True)
# The real loader writes one sector after the other into the flash memory, so the file has to lie in one piece.
at = drive.read_bytes().find(wanted)
if at < 0:
    sys.exit("the file is in pieces")
print(f"it is in one piece from cluster {(at - 3584) // 1024 + 2} on", flush=True)
time.sleep(1)
(hub / "detach").write_text("0")
print("the loader is closed", flush=True)
