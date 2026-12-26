/* Essai : une fenêtre « UIAccess » reste-t-elle visible par-dessus un jeu en
   plein écran exclusif ? Rien n'est chargé dans le jeu ni lu chez lui : ce
   programme affiche une bulle, et note chaque seconde ce que Windows dit de
   l'application au premier plan. */
#define UNICODE
#define _UNICODE
#include <windows.h>
#include <shellapi.h>
#include <stdio.h>

#define W 460
#define H 64

static BOOL ui_access(void) {
    HANDLE token;
    DWORD on = 0, len;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return FALSE;
    GetTokenInformation(token, TokenUIAccess, &on, sizeof on, &len);
    CloseHandle(token);
    return on != 0;
}

static LRESULT CALLBACK on_message(HWND w, UINT m, WPARAM a, LPARAM b) {
    if (m == WM_DESTROY) { PostQuitMessage(0); return 0; }
    return DefWindowProcW(w, m, a, b);
}

static void draw(HWND w, const wchar_t *text) {
    BITMAPINFO info = {0};
    info.bmiHeader.biSize = sizeof info.bmiHeader;
    info.bmiHeader.biWidth = W;
    info.bmiHeader.biHeight = -H;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    DWORD *bits = NULL;
    HBITMAP map = CreateDIBSection(dc, &info, DIB_RGB_COLORS, (void **)&bits, NULL, 0);
    if (map && bits) {
        HGDIOBJ old = SelectObject(dc, map);
        HBRUSH back = CreateSolidBrush(RGB(255, 106, 26));
        RECT r = {0, 0, W, H};
        FillRect(dc, &r, back);
        DeleteObject(back);
        HFONT font = CreateFontW(-22, 0, 0, 0, FW_BOLD, 0, 0, 0, DEFAULT_CHARSET, 0, 0,
                                 ANTIALIASED_QUALITY, 0, L"Segoe UI");
        HGDIOBJ was = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, RGB(20, 21, 24));
        DrawTextW(dc, text, -1, &r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        GdiFlush();
        for (int i = 0; i < W * H; i++) bits[i] |= 0xff000000u;
        POINT from = {0, 0};
        SIZE size = {W, H};
        BLENDFUNCTION blend = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
        UpdateLayeredWindow(w, screen, NULL, &size, dc, &from, 0, &blend, ULW_ALPHA);
        SelectObject(dc, was);
        DeleteObject(font);
        SelectObject(dc, old);
    }
    if (map) DeleteObject(map);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
}

int WINAPI wWinMain(HINSTANCE self, HINSTANCE prev, PWSTR args, int show) {
    (void)prev; (void)args; (void)show;
    CreateMutexW(NULL, FALSE, L"ZogmateEssaiOverlay");
    if (GetLastError() == ERROR_ALREADY_EXISTS) return 0;
    WNDCLASSW c = {0};
    c.lpfnWndProc = on_message;
    c.hInstance = self;
    c.lpszClassName = L"ZogmateEssaiOverlay";
    RegisterClassW(&c);
    HWND w = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        c.lpszClassName, L"Essai overlay Zogmate", WS_POPUP, 0, 0, W, H, NULL, NULL, self, NULL);
    if (!w) return 1;
    wchar_t path[MAX_PATH];
    ExpandEnvironmentStringsW(L"%LOCALAPPDATA%\\zogmate-essai-overlay.log", path, MAX_PATH);
    FILE *log = _wfopen(path, L"w, ccs=UTF-8");
    BOOL allowed = ui_access();
    if (log) fwprintf(log, L"UIAccess : %ls\n", allowed ? L"oui" : L"non");
    ShowWindow(w, SW_SHOWNOACTIVATE);
    /* Se ferme seul au bout de dix minutes. */
    for (int tick = 0; tick < 2400; tick++) {
        if (tick % 4 == 0) {
            wchar_t text[96], title[128] = L"";
            QUERY_USER_NOTIFICATION_STATE state = 0;
            HWND front = GetForegroundWindow();
            RECT r = {0};
            GetWindowTextW(front, title, 128);
            GetWindowRect(front, &r);
            SHQueryUserNotificationState(&state);
            swprintf(text, 96, L"Essai Zogmate, UIAccess %ls, %d s", allowed ? L"oui" : L"non", tick / 4);
            draw(w, text);
            if (log) {
                fwprintf(log, L"%4d s  exclusif=%ls  etat=%d  %ldx%ld  %ls\n", tick / 4,
                         state == QUNS_RUNNING_D3D_FULL_SCREEN ? L"oui" : L"non", (int)state,
                         r.right - r.left, r.bottom - r.top, title);
                fflush(log);
            }
        }
        int x = (GetSystemMetrics(SM_CXSCREEN) - W) / 2;
        SetWindowPos(w, HWND_TOPMOST, x, 60, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        MSG m;
        while (PeekMessageW(&m, NULL, 0, 0, PM_REMOVE)) {
            if (m.message == WM_QUIT) return 0;
            DispatchMessageW(&m);
        }
        Sleep(250);
    }
    return 0;
}
