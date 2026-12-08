"""LAN play for the jmod launcher.

Multiplayer runs through `iw4l-master` (a relay and lobby list, see docs/MASTER.md).
For LAN play the host runs one on this Mac; the host's game and every friend's
game connect to it. The master's certificate names the fixed label
`iw4l-prod`, never an address, so a changed IP needs no new certificate; the
games trust only `ca.pem` from iw4l-artifacts/lan/ca.
"""

import socket
import subprocess
from pathlib import Path

PORT = 4433
SERVER_NAME = "iw4l-prod"


def ca_dir(root: Path) -> Path:
    return root / "iw4l-artifacts" / "lan" / "ca"


def ensure_certs(root: Path) -> Path:
    """The LAN CA and the master's certificate, made once (the steps of
    `cargo xtask certs`). Returns the folder."""
    d = ca_dir(root)
    names = ["ca.key", "ca.pem", "server.key", "server.pem"]
    have = [(d / n).is_file() for n in names]
    if all(have):
        return d
    if any(have):
        raise RuntimeError(f"{d} holds only some of {', '.join(names)}; move it aside to make new ones")
    d.mkdir(parents=True, exist_ok=True)
    d.chmod(0o700)

    def run(*args):
        subprocess.run(["openssl", *args], cwd=d, check=True, capture_output=True)

    run("genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:3072", "-out", "ca.key")
    run("req", "-x509", "-new", "-sha256", "-days", "3650", "-key", "ca.key", "-out", "ca.pem",
        "-subj", "/CN=jmod LAN CA")
    run("genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:3072", "-out", "server.key")
    run("req", "-new", "-key", "server.key", "-out", "server.csr", "-subj", f"/CN={SERVER_NAME}")
    (d / "server.ext").write_text(
        "basicConstraints=critical,CA:FALSE\n"
        "keyUsage=critical,digitalSignature,keyEncipherment\n"
        "extendedKeyUsage=serverAuth\n"
        "subjectAltName=DNS:iw4l-prod,DNS:iw4l-dev\n")
    run("x509", "-req", "-sha256", "-days", "825", "-in", "server.csr", "-CA", "ca.pem",
        "-CAkey", "ca.key", "-CAserial", "ca.srl", "-CAcreateserial", "-extfile", "server.ext",
        "-out", "server.pem")
    for leftover in ("server.csr", "server.ext"):
        (d / leftover).unlink(missing_ok=True)
    for key in ("ca.key", "server.key"):
        (d / key).chmod(0o600)
    return d


def lan_address() -> str:
    """This Mac's address on the local network (what friends type to join)."""
    probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        probe.connect(("10.255.255.255", 1))  # UDP connect sends nothing
        return probe.getsockname()[0]
    except OSError:
        return "127.0.0.1"
    finally:
        probe.close()


def master_running() -> bool:
    """Whether something already holds the master's UDP port."""
    probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        probe.bind(("0.0.0.0", PORT))
        return False
    except OSError:
        return True
    finally:
        probe.close()


def start_master(binary: Path, root: Path, log: Path, detached: bool) -> subprocess.Popen:
    d = ensure_certs(root)
    log.parent.mkdir(parents=True, exist_ok=True)
    out = open(log, "ab")
    return subprocess.Popen(
        [str(binary), "serve", "--bind", f"0.0.0.0:{PORT}",
         "--cert", str(d / "server.pem"), "--key", str(d / "server.key")],
        cwd=root, stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT,
        start_new_session=detached)


def with_port(address: str) -> str:
    address = address.strip()
    return address if ":" in address else f"{address}:{PORT}"


def game_env(root: Path, address: str, host_name: str | None) -> dict:
    """What the game reads to use a master (net/src/transport/master.rs)."""
    env = {
        "IW4L_MASTER_ADDR": with_port(address),
        "IW4L_MASTER_SERVER_NAME": SERVER_NAME,
        "IW4L_MASTER_CA_CERT": str(ca_dir(root) / "ca.pem"),
    }
    if host_name:
        env["IW4L_MASTER_HOST_NAME"] = host_name
    return env
