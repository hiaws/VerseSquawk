"""What the taskbar shows of a window.  python taskbar.py SECONDS  prints a line each time that one blinks: time, process."""

import ctypes
import sys
import time
from ctypes import wintypes as w

user = ctypes.WinDLL("user32")
LRESULT, INT = ctypes.c_ssize_t, ctypes.c_int
PROC = ctypes.WINFUNCTYPE(LRESULT, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
EACH = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
user.DefWindowProcW.argtypes, user.DefWindowProcW.restype = [w.HWND, w.UINT, w.WPARAM, w.LPARAM], LRESULT
user.CreateWindowExW.argtypes = [w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD, INT, INT, INT, INT, w.HWND, w.HMENU, w.HINSTANCE, w.LPVOID]
user.CreateWindowExW.restype = w.HWND
user.RegisterShellHookWindow.argtypes = [w.HWND]
user.GetWindowThreadProcessId.argtypes = [w.HWND, ctypes.POINTER(w.DWORD)]
user.GetWindowTextW.argtypes = [w.HWND, w.LPWSTR, INT]
user.IsIconic.argtypes = user.IsWindowVisible.argtypes = [w.HWND]
user.ShowWindow.argtypes = [w.HWND, INT]
user.EnumWindows.argtypes = [EACH, w.LPARAM]
user.SetTimer.argtypes = [w.HWND, ctypes.c_size_t, w.UINT, w.LPVOID]
FLASH, SHOW_BUT_NOT_ACTIVE = 0x8006, 4


class WindowClass(ctypes.Structure):
    _fields_ = [
        ("style", w.UINT),
        ("proc", PROC),
        ("class_extra", INT),
        ("window_extra", INT),
        ("instance", w.HINSTANCE),
        ("icon", w.HANDLE),
        ("cursor", w.HANDLE),
        ("background", w.HANDLE),
        ("menu", w.LPCWSTR),
        ("name", w.LPCWSTR),
    ]


def process(window):
    pid = w.DWORD()
    user.GetWindowThreadProcessId(window, ctypes.byref(pid))
    return pid.value


def windows(pid, name="Verseband"):
    """Of this process, or of all: each window with this name, whether it is visible, and whether it is minimized."""
    found = []

    @EACH
    def each(window, _):
        title = ctypes.create_unicode_buffer(40)
        user.GetWindowTextW(window, title, 40)
        if pid in (None, process(window)) and title.value == name:
            found.append((window, bool(user.IsWindowVisible(window)), bool(user.IsIconic(window))))
        return True

    user.EnumWindows(each, 0)
    return found


def restore(pid):
    for window, _, minimized in windows(pid):
        if minimized:
            user.ShowWindow(window, SHOW_BUT_NOT_ACTIVE)


def listen(seconds):
    hook = user.RegisterWindowMessageW("SHELLHOOK")

    @PROC
    def heard(window, message, what, about):
        if message == hook and what == FLASH:
            print(round(time.time(), 2), process(about), flush=True)
        return user.DefWindowProcW(window, message, what, about)

    user.RegisterClassW(ctypes.byref(WindowClass(proc=heard, name="verseband-test")))
    window = user.CreateWindowExW(0, "verseband-test", "", 0, 0, 0, 0, 0, None, None, None, None)
    user.RegisterShellHookWindow(window)
    user.SetTimer(window, 1, 200, None)
    print("ready", flush=True)
    message, end = w.MSG(), time.time() + seconds
    while time.time() < end and user.GetMessageW(ctypes.byref(message), None, 0, 0) > 0:
        user.DispatchMessageW(ctypes.byref(message))


if __name__ == "__main__":
    listen(float(sys.argv[1]))
