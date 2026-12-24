/* Tests only (platform/ultar-wayland/tests/wine.rs): asks for files in every way comdlg32 has and
 * writes what came to C:\picktest.txt, a line each. The launcher's stand-in answers in this order:
 * one file · one file · two files · a new file · nothing · two files · a new file. */
#define COBJMACROS
#define UNICODE
#define _WIN32_WINNT 0x0601
#include <windows.h>
#include <commdlg.h>
#include <shlobj.h>
#include <shobjidl.h>

static HANDLE out;

static void say(const WCHAR *line)
{
    char text[4096];
    DWORD n = WideCharToMultiByte(CP_UTF8, 0, line, -1, text, sizeof(text) - 1, NULL, NULL), done;
    text[n - 1] = '\n';
    WriteFile(out, text, n, &done, NULL);
}

/* The path below C:\ultar and what the file holds. */
static void say_file(const WCHAR *what, const WCHAR *path)
{
    WCHAR line[1024];
    char text[64] = "";
    DWORD got = 0;
    HANDLE file = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        ReadFile(file, text, sizeof(text) - 1, &got, NULL);
        CloseHandle(file);
    }
    wsprintfW(line, L"%s %s: %S", what, path, file == INVALID_HANDLE_VALUE ? "no file" : text);
    say(line);
}

static void save_file(const WCHAR *what, const WCHAR *path)
{
    static const char text[] = "saved by a Windows program";
    DWORD done;
    HANDLE file = CreateFileW(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        WriteFile(file, text, sizeof(text) - 1, &done, NULL);
        CloseHandle(file);
    }
    say_file(what, path);
}

static void functions(void)
{
    WCHAR path[2048] = L"", title[64], line[256], *name;
    char narrow[2048] = "";
    OPENFILENAMEW w = { .lStructSize = sizeof(w), .lpstrFile = path, .nMaxFile = 2048, .lpstrFileTitle = title,
                        .nMaxFileTitle = 64, .lpstrFilter = L"Text\0*.txt\0All\0*.*\0", .nFilterIndex = 1 };
    OPENFILENAMEA a = { .lStructSize = sizeof(a), .lpstrFile = narrow, .nMaxFile = 2048 };
    BOOL ok = GetOpenFileNameW(&w);
    wsprintfW(line, L"open %d title %s name at %d extension at %d", ok, title, w.nFileOffset, w.nFileExtension);
    say(line);
    say_file(L"open", path);
    ok = GetOpenFileNameA(&a);
    MultiByteToWideChar(CP_ACP, 0, narrow, -1, path, 2048);
    say_file(ok ? L"open-a" : L"open-a refused", path);
    path[0] = 0;
    w.Flags = OFN_EXPLORER | OFN_ALLOWMULTISELECT;
    if (GetOpenFileNameW(&w)) {
        for (name = path + lstrlenW(path) + 1; *name; name += lstrlenW(name) + 1) {
            wsprintfW(line, L"%s\\%s", path, name);
            say_file(L"several", line);
        }
    }
    lstrcpyW(path, L"C:\\somewhere\\Rechnung");
    w.Flags = 0;
    if (GetSaveFileNameW(&w)) save_file(L"save", path);
    path[0] = 0;
    ok = GetOpenFileNameW(&w);
    wsprintfW(line, L"nothing %d error %lu", ok, CommDlgExtendedError());
    say(line);
    /* what is not made in Ultar's library still comes from Wine's */
    title[0] = 0;
    GetFileTitleW(L"C:\\a\\b.txt", title, 64);
    wsprintfW(line, L"forwarded %s", title);
    say(line);
}

static void show_item(const WCHAR *what, IShellItem *item, BOOL save)
{
    WCHAR *path = NULL;
    if (SUCCEEDED(IShellItem_GetDisplayName(item, SIGDN_FILESYSPATH, &path))) {
        if (save) save_file(what, path); else say_file(what, path);
        CoTaskMemFree(path);
    }
    IShellItem_Release(item);
}

static void objects(void)
{
    IFileOpenDialog *open;
    IFileSaveDialog *save;
    IShellItemArray *items;
    IShellItem *item;
    WCHAR line[64];
    DWORD count = 0, i;
    HRESULT hr = CoCreateInstance(&CLSID_FileOpenDialog, NULL, CLSCTX_ALL, &IID_IFileOpenDialog, (void **)&open);
    if (SUCCEEDED(hr)) {
        IFileOpenDialog_SetOptions(open, FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM);
        hr = IFileOpenDialog_Show(open, NULL);
        if (SUCCEEDED(hr) && SUCCEEDED(hr = IFileOpenDialog_GetResults(open, &items))) {
            IShellItemArray_GetCount(items, &count);
            for (i = 0; i < count; i++)
                if (SUCCEEDED(IShellItemArray_GetItemAt(items, i, &item))) show_item(L"object", item, FALSE);
            IShellItemArray_Release(items);
        }
        IFileOpenDialog_Release(open);
    }
    wsprintfW(line, L"object %lu files %08lx", count, hr);
    say(line);
    hr = CoCreateInstance(&CLSID_FileSaveDialog, NULL, CLSCTX_ALL, &IID_IFileSaveDialog, (void **)&save);
    if (SUCCEEDED(hr)) {
        IFileSaveDialog_SetFileName(save, L"Bericht");
        IFileSaveDialog_SetDefaultExtension(save, L"txt");
        hr = IFileSaveDialog_Show(save, NULL);
        if (SUCCEEDED(hr) && SUCCEEDED(hr = IFileSaveDialog_GetResult(save, &item))) show_item(L"object-save", item, TRUE);
        IFileSaveDialog_Release(save);
    }
    wsprintfW(line, L"object-save %08lx", hr);
    say(line);
}

int WINAPI WinMain(HINSTANCE self, HINSTANCE before, char *line, int show)
{
    (void)self; (void)before; (void)line; (void)show;
    out = CreateFileW(L"C:\\picktest.txt", GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
    if (out == INVALID_HANDLE_VALUE) return 1;
    CoInitialize(NULL);
    functions();
    objects();
    CoUninitialize();
    say(L"end");
    CloseHandle(out);
    return 0;
}
