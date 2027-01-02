"""A desktop of its own for the tests, which nobody sees. Windows on it cannot come in front of what the player does."""

import ctypes
import subprocess
import winreg
from ctypes import wintypes as w

user, kernel = ctypes.WinDLL("user32", use_last_error=True), ctypes.WinDLL("kernel32", use_last_error=True)
ALL, NAME, NO_CONSOLE, NEW_ENVIRONMENT = 0x10000000, 2, 0x08000000, 0x400
user.CreateDesktopW.argtypes = [w.LPCWSTR, w.LPCWSTR, w.LPVOID, w.DWORD, w.DWORD, w.LPVOID]
user.CreateDesktopW.restype = user.GetThreadDesktop.restype = w.HANDLE
user.GetThreadDesktop.argtypes = [w.DWORD]
user.GetUserObjectInformationW.argtypes = [w.HANDLE, ctypes.c_int, w.LPVOID, w.DWORD, w.LPVOID]
kernel.WaitForSingleObject.argtypes = [w.HANDLE, w.DWORD]
kernel.GetExitCodeProcess.argtypes = [w.HANDLE, ctypes.POINTER(w.DWORD)]
kernel.CloseHandle.argtypes = [w.HANDLE]

# What the browser part of the window is started with. A window that lies behind others would else rest.
BROWSER = (
    "--remote-debugging-port=0 --mute-audio --lang=en-US --disable-features=CalculateNativeWinOcclusion "
    "--disable-backgrounding-occluded-windows --disable-renderer-backgrounding"
)


def is_admin():
    return bool(ctypes.windll.shell32.IsUserAnAdmin())


def takes_it():
    """With administrator rights WebView2 ignores the environment, and takes this only from a policy of the computer."""
    if not is_admin():
        return True
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments") as k:
            return winreg.QueryValueEx(k, "verseband.exe")[0] == BROWSER
    except OSError:
        return False


class Startup(ctypes.Structure):
    _fields_ = [
        ("size", w.DWORD),
        ("reserved", w.LPWSTR),
        ("desktop", w.LPWSTR),
        ("title", w.LPWSTR),
        *((name, w.DWORD) for name in ("x", "y", "width", "height", "columns", "rows", "colour", "flags")),
        ("show", w.WORD),
        ("reserved_size", w.WORD),
        ("reserved_2", w.LPVOID),
        *((name, w.HANDLE) for name in ("stdin", "stdout", "stderr")),
    ]


class Started(ctypes.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("thread_id", w.DWORD)]


kernel.CreateProcessW.argtypes = [w.LPCWSTR, w.LPWSTR, w.LPVOID, w.LPVOID, w.BOOL, w.DWORD, w.LPVOID, w.LPCWSTR, w.LPVOID, w.LPVOID]


def create(name):
    """It is there as long as this program or one on it runs."""
    if not user.CreateDesktopW(name, None, None, 0, ALL, None):
        raise ctypes.WinError(ctypes.get_last_error())


def current():
    """The desktop that this program is on."""
    name = ctypes.create_unicode_buffer(256)
    user.GetUserObjectInformationW(user.GetThreadDesktop(kernel.GetCurrentThreadId()), NAME, name, ctypes.sizeof(name), None)
    return name.value


class Process:
    """A program on that desktop. All that it starts is there as well. subprocess has no way to say the desktop."""

    def __init__(self, command, env, desktop):
        startup, started = Startup(desktop=desktop), Started()
        startup.size = ctypes.sizeof(startup)
        line = ctypes.create_unicode_buffer(subprocess.list2cmdline(command))
        block = ctypes.create_unicode_buffer("".join(f"{key}={value}\0" for key, value in env.items()) + "\0")
        flags = NO_CONSOLE | NEW_ENVIRONMENT
        if not kernel.CreateProcessW(None, line, None, None, False, flags, block, None, ctypes.byref(startup), ctypes.byref(started)):
            raise ctypes.WinError(ctypes.get_last_error())
        kernel.CloseHandle(started.thread)
        self.handle, self.pid = started.process, started.pid

    def wait(self, seconds):
        """What it ended with, or None if it still runs."""
        if kernel.WaitForSingleObject(self.handle, int(seconds * 1000)):
            return None
        code = w.DWORD()
        kernel.GetExitCodeProcess(self.handle, ctypes.byref(code))
        return code.value
