import os
import subprocess
import sys
import time
from contextlib import contextmanager
from pathlib import Path

TIMEOUT = 30
BIN_DIR = (
    Path(sys.argv[1]).resolve()
    if len(sys.argv) > 1
    else Path(__file__).resolve().parents[1] / "target" / "debug"
)


@contextmanager
def start_process(command, **kwargs):
    process = subprocess.Popen(command, **kwargs)
    try:
        yield process
    finally:
        if process.poll() is None:
            process.kill()
        process.wait()


def wait_for(process, description, query):
    deadline = time.monotonic() + TIMEOUT
    while time.monotonic() < deadline:
        if (code := process.poll()) is not None:
            raise RuntimeError(f"Process exited with code {code} before {description}")
        if result := query():
            return result
        time.sleep(0.1)
    raise RuntimeError(f"Timed out waiting for {description}")


def wmctrl(*args):
    return subprocess.run(
        ["wmctrl", *args], capture_output=True, text=True, timeout=5, check=True
    ).stdout


def editor_window(pid):
    try:
        windows = wmctrl("-lp")
    except subprocess.CalledProcessError as error:
        if "Cannot get client list properties" in error.stderr:
            return None
        raise RuntimeError(f"Could not list editor windows: {error.stderr.strip()}") from error

    for row in windows.splitlines():
        columns = row.split(maxsplit=4)
        if len(columns) == 5 and columns[2] == str(pid) and columns[4] == "NOVA Editor":
            return columns[0]
    return None


def smoke_editor():
    def openbox_is_ready():
        try:
            return "Name: Openbox" in wmctrl("-m")
        except subprocess.CalledProcessError:
            return False

    with start_process(["openbox"]) as window_manager:
        wait_for(window_manager, "Openbox to manage the virtual display", openbox_is_ready)
        with start_process([BIN_DIR / "nova_editor"]) as editor:
            window = wait_for(editor, "the NOVA Editor window", lambda: editor_window(editor.pid))
            subprocess.run(["wmctrl", "-ic", window], check=True, timeout=5)
            if (code := editor.wait(timeout=TIMEOUT)) != 0:
                raise RuntimeError(f"Editor exited with code {code} after its close request")
    print("Editor: opened on Xvfb and exited with code 0 after a window close request.", flush=True)


def smoke_runtime():
    env = os.environ.copy()
    for key in ("DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"):
        env.pop(key, None)
    executable = "nova_runtime.exe" if sys.platform == "win32" else "nova_runtime"
    subprocess.run([BIN_DIR / executable, "--headless"], env=env, check=True, timeout=TIMEOUT)
    print("Runtime: --headless exited with code 0 without a display.", flush=True)


if __name__ == "__main__":
    try:
        smoke_runtime()
        if sys.platform == "linux":
            smoke_editor()
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        sys.exit(f"Smoke test failed: {error}")
