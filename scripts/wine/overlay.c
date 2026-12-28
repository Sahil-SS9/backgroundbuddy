// An invisible window over the whole screen, as graphics drivers and recorders leave behind: it has
// a title and counts as visible, but nobody sees it and it does not minimise.
#include <windows.h>
static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l) {
  if (m == WM_SYSCOMMAND && (w & 0xfff0) == SC_MINIMIZE) return 0;
  if (m == WM_WINDOWPOSCHANGING && IsIconic(h)) return 0;
  if (m == WM_SIZE && w == SIZE_MINIMIZED) { ShowWindow(h, SW_SHOWNOACTIVATE); return 0; }
  return DefWindowProcA(h, m, w, l);
}
int WINAPI WinMain(HINSTANCE i, HINSTANCE p, LPSTR c, int s) {
  WNDCLASSA k = {0}; k.lpfnWndProc = proc; k.hInstance = i; k.lpszClassName = "PretendOverlay"; RegisterClassA(&k);
  // the second one is tiny and not see-through, but has no button to minimise it either
  HWND w = CreateWindowExA(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST, "PretendOverlay", "Graphics Overlay", WS_POPUP | WS_VISIBLE, 0, 0, 1280, 1024, 0, 0, i, 0);
  CreateWindowExA(WS_EX_TOPMOST, "PretendOverlay", "Tiny Helper", WS_POPUP | WS_VISIBLE, 1270, 1010, 4, 4, 0, 0, i, 0);
  SetLayeredWindowAttributes(w, 0, 0, LWA_ALPHA);
  MSG m; while (GetMessageA(&m, 0, 0, 0)) { TranslateMessage(&m); DispatchMessageA(&m); } return 0;
}
