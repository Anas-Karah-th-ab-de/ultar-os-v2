/* The file dialog of Windows programs in the Ultar Linux area (OFFEN-PLAN 9.6d,
 * docs/archiv/integration/ultar-foreign.md "The file dialog").
 *
 * Wine shows its own dialog, which sees nothing but the app's own C:. This library takes the
 * place of comdlg32.dll: GetOpenFileName, GetSaveFileName and the objects FileOpenDialog and
 * FileSaveDialog ask the person through the Files window of Ultar instead. Everything else of
 * comdlg32 goes to Wine's own library, kept beside it as cdlgwine.dll (make-pick.sh writes the
 * forwards from its export table).
 *
 * The question is a small text file for the bridge (platform/ultar-wayland/src/files/slips.rs):
 *   C:\ultar\ask\<name>.ask    "open", "several" or "save", then the suggested name
 *   C:\ultar\ask\<name>.done   "chosen", "cancelled" or "refused", then one path below C:\ultar a line
 *   C:\ultar\ask\<name>.gone   nobody waits for the answer any more
 * Without that folder (no bridge, no channel to the launcher), when the question is refused and for
 * choosing a folder (no folder is ever handed over) Wine's own dialog comes as before.
 */
#define COBJMACROS
#define _COMDLG32_ /* its functions are made here, not imported */
#define UNICODE
#define _WIN32_WINNT 0x0601
#include <windows.h>
#include <commdlg.h>
#include <cderr.h>
#include <shlobj.h>
#include <shobjidl.h>

#define ROOT L"C:\\ultar\\"
#define ASK ROOT L"ask"
#define MAX_ANSWER (256 * 1024)
#define MAX_SINKS 8

static DWORD last_error;
static LONG number;

static void *take(SIZE_T bytes) { return HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, bytes); }
static void leave(void *p) { if (p) HeapFree(GetProcessHeap(), 0, p); }

static FARPROC wine(const char *name)
{
    static HMODULE library;
    if (!library) library = LoadLibraryW(L"cdlgwine.dll");
    return library ? GetProcAddress(library, name) : NULL;
}

/* --- the question ------------------------------------------------------------------------- */

enum { NOT_ASKED, CANCELLED, CHOSEN };

/* What the person chose: `count` Windows paths, one after the other, each ended by a zero. */
struct answer { int what; UINT count; WCHAR *paths; };

static BOOL there(const WCHAR *path, DWORD kind)
{
    DWORD a = GetFileAttributesW(path);
    return a != INVALID_FILE_ATTRIBUTES && (a & FILE_ATTRIBUTE_DIRECTORY) == kind;
}

static BOOL write_whole(const WCHAR *path, const char *text, DWORD length)
{
    HANDLE file = CreateFileW(path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    DWORD written = 0;
    if (file == INVALID_HANDLE_VALUE) return FALSE;
    if (!WriteFile(file, text, length, &written, NULL)) written = 0;
    CloseHandle(file);
    return written == length;
}

static BOOL write_question(const WCHAR *stem, const char *what, const WCHAR *name)
{
    WCHAR new[MAX_PATH], ask[MAX_PATH];
    char text[2048];
    DWORD length = lstrlenA(what);
    lstrcpyA(text, what);
    text[length++] = '\n';
    length += WideCharToMultiByte(CP_UTF8, 0, name, lstrlenW(name), text + length, sizeof(text) - length - 1, NULL, NULL);
    text[length++] = '\n';
    wsprintfW(new, L"%s.new", stem);
    wsprintfW(ask, L"%s.ask", stem);
    /* whole or not at all: the bridge looks for .ask */
    return write_whole(new, text, length) && MoveFileW(new, ask);
}

/* The answer as text, ended by a zero (to be left with `leave`). */
static WCHAR *read_answer(const WCHAR *done)
{
    HANDLE file = CreateFileW(done, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    DWORD size, got = 0;
    char *bytes = NULL;
    WCHAR *text = NULL;
    int wide;
    if (file == INVALID_HANDLE_VALUE) return NULL;
    size = GetFileSize(file, NULL);
    if (size && size <= MAX_ANSWER && (bytes = take(size)) && ReadFile(file, bytes, size, &got, NULL) && got == size) {
        wide = MultiByteToWideChar(CP_UTF8, 0, bytes, size, NULL, 0);
        if ((text = take((wide + 1) * sizeof(WCHAR)))) MultiByteToWideChar(CP_UTF8, 0, bytes, size, text, wide);
    }
    leave(bytes);
    CloseHandle(file);
    return text;
}

static void understand(const WCHAR *text, struct answer *answer)
{
    const WCHAR *line = text, *end;
    WCHAR *to;
    UINT lines = 0;
    if (!text) return;
    for (end = text; *end; end++) lines += *end == '\n';
    if (text[0] == 'c' && text[1] == 'a') answer->what = CANCELLED;
    if (text[0] != 'c' || text[1] != 'h') return;
    to = answer->paths = take(((end - text) + (lines + 1) * lstrlenW(ROOT) + 2) * sizeof(WCHAR));
    if (!to) return;
    while (*line && *line != '\n') line++;
    while (*line && *++line) {
        for (end = line; *end && *end != '\n'; end++) ;
        if (end > line) {
            lstrcpyW(to, ROOT);
            for (to += lstrlenW(ROOT); line < end; line++) *to++ = *line == '/' ? '\\' : *line;
            *to++ = 0;
            answer->count++;
        }
        line = end;
    }
    if (answer->count) answer->what = CHOSEN;
}

/* The windows of the program stay alive while the person chooses; FALSE: the program is to end. */
static BOOL wait_a_moment(void)
{
    MSG msg;
    MsgWaitForMultipleObjects(0, NULL, FALSE, 100, QS_ALLINPUT);
    while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.message == WM_QUIT) {
            PostQuitMessage((int)msg.wParam);
            return FALSE;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    return TRUE;
}

static struct answer ask(HWND owner, const char *what, const WCHAR *name)
{
    struct answer answer = { NOT_ASKED, 0, NULL };
    WCHAR stem[MAX_PATH], done[MAX_PATH], gone[MAX_PATH], *text;
    BOOL enabled, going = TRUE;
    if (!there(ASK, FILE_ATTRIBUTE_DIRECTORY)) return answer;
    wsprintfW(stem, ASK L"\\%lu-%lu", GetCurrentProcessId(), (DWORD)InterlockedIncrement(&number));
    wsprintfW(done, L"%s.done", stem);
    wsprintfW(gone, L"%s.gone", stem);
    if (!write_question(stem, what, name)) return answer;
    enabled = owner && IsWindow(owner) && !EnableWindow(owner, FALSE);
    /* the bridge is the parent of every program here: while the folder is there, it answers */
    while (going && !there(done, 0) && there(ASK, FILE_ATTRIBUTE_DIRECTORY)) going = wait_a_moment();
    if (enabled) {
        EnableWindow(owner, TRUE);
        SetForegroundWindow(owner);
    }
    if (!going) {
        write_whole(gone, "", 0);
        answer.what = CANCELLED;
        return answer;
    }
    text = read_answer(done);
    understand(text, &answer);
    leave(text);
    DeleteFileW(done);
    return answer;
}

/* --- the name to suggest -------------------------------------------------------------------- */

static const WCHAR *last_part(const WCHAR *path)
{
    const WCHAR *part = path;
    for (; *path; path++) if (*path == '\\' || *path == '/' || *path == ':') part = path + 1;
    return part;
}

static const WCHAR *extension(const WCHAR *name)
{
    const WCHAR *dot = NULL;
    for (; *name; name++) if (*name == '.') dot = name + 1;
    return dot && *dot ? dot : NULL;
}

/* The one extension a filter such as "*.txt" or "*.txt;*.log" begins with. */
static void filter_extension(const WCHAR *filter, WCHAR *to, int room)
{
    int n = 0;
    if (filter && filter[0] == '*' && filter[1] == '.')
        for (filter += 2; *filter && *filter != ';' && *filter != '*' && *filter != '?' && n < room - 1; filter++)
            to[n++] = *filter;
    to[n] = 0;
}

/* `name` with the program's extension when it has none. */
static void suggest(WCHAR *to, int room, const WCHAR *name, const WCHAR *standard, const WCHAR *filter)
{
    WCHAR own[32];
    lstrcpynW(to, name ? last_part(name) : L"", room - 34);
    filter_extension(filter, own, 32);
    if (!to[0] || extension(to)) return;
    if (!own[0] && standard) lstrcpynW(own, standard[0] == '.' ? standard + 1 : standard, 32);
    if (own[0]) {
        lstrcatW(to, L".");
        lstrcatW(to, own);
    }
}

static struct answer ask_for(HWND owner, BOOL save, BOOL several, const WCHAR *name, const WCHAR *standard,
                             const WCHAR *filter)
{
    WCHAR suggested[MAX_PATH] = L"";
    if (save) suggest(suggested, MAX_PATH, name, standard, filter);
    if (save && !suggested[0]) suggest(suggested, MAX_PATH, L"document", standard, filter);
    last_error = 0;
    return ask(owner, save ? "save" : several ? "several" : "open", suggested);
}

/* --- GetOpenFileName, GetSaveFileName --------------------------------------------------------- */

/* The paths as such a call returns them: one path, or the common folder and then the names. */
static WCHAR *as_list(const struct answer *a, BOOL several, UINT *length)
{
    const WCHAR *path = a->paths;
    UINT i, skip = lstrlenW(ROOT), n = 0;
    WCHAR *list;
    for (i = 0; i < a->count; i++) { n += lstrlenW(path) + 1; path += lstrlenW(path) + 1; }
    if (!(list = take((n + skip + 2) * sizeof(WCHAR)))) return NULL;
    path = a->paths;
    if (!several || a->count == 1) {
        lstrcpyW(list, path);
        *length = lstrlenW(list) + (several ? 2 : 1);
        return list;
    }
    lstrcpyW(list, ROOT);
    list[skip - 1] = 0;
    for (n = skip, i = 0; i < a->count; i++) {
        lstrcpyW(list + n, path + skip);
        n += lstrlenW(list + n) + 1;
        path += lstrlenW(path) + 1;
    }
    *length = n + 1;
    return list;
}

/* The pattern `index` (from 1) of the pairs "name", "pattern" of a filter. */
static const WCHAR *filter_at(const WCHAR *filter, DWORD index)
{
    DWORD i;
    if (!filter || !index) return NULL;
    for (i = 1; *filter; i++) {
        filter += lstrlenW(filter) + 1;
        if (i == index) return filter;
        filter += lstrlenW(filter) + 1;
    }
    return NULL;
}

static BOOL give(OPENFILENAMEW *o, const WCHAR *list, UINT length, BOOL many)
{
    const WCHAR *name = many ? list + lstrlenW(list) + 1 : last_part(list), *dot = extension(name);
    if (!o->lpstrFile || o->nMaxFile < length) {
        if (o->lpstrFile && o->nMaxFile) o->lpstrFile[0] = (WCHAR)length;
        last_error = FNERR_BUFFERTOOSMALL;
        return FALSE;
    }
    CopyMemory(o->lpstrFile, list, length * sizeof(WCHAR));
    o->nFileOffset = (WORD)(name - list);
    o->nFileExtension = many || !dot ? 0 : (WORD)(dot - list);
    if (o->lpstrFileTitle && o->nMaxFileTitle) lstrcpynW(o->lpstrFileTitle, last_part(name), o->nMaxFileTitle);
    o->Flags &= ~(OFN_READONLY | OFN_EXTENSIONDIFFERENT);
    return TRUE;
}

static BOOL dialog_w(OPENFILENAMEW *o, BOOL save)
{
    BOOL several = !save && (o->Flags & OFN_ALLOWMULTISELECT) && (o->Flags & OFN_EXPLORER), ok = FALSE;
    const WCHAR *filter = filter_at(o->lpstrFilter, o->nFilterIndex);
    struct answer a = ask_for(o->hwndOwner, save, several, o->lpstrFile, o->lpstrDefExt, filter);
    UINT length = 0;
    WCHAR *list;
    if (a.what == NOT_ASKED) {
        BOOL (WINAPI *own)(OPENFILENAMEW *) = (void *)wine(save ? "GetSaveFileNameW" : "GetOpenFileNameW");
        return own ? own(o) : FALSE;
    }
    if (a.what == CHOSEN && (list = as_list(&a, several, &length))) {
        ok = give(o, list, length, several && a.count > 1);
        leave(list);
    }
    leave(a.paths);
    return ok;
}

static WCHAR *widened(const char *text)
{
    int n = text ? MultiByteToWideChar(CP_ACP, 0, text, -1, NULL, 0) : 0;
    WCHAR *wide = n ? take(n * sizeof(WCHAR)) : NULL;
    if (wide) MultiByteToWideChar(CP_ACP, 0, text, -1, wide, n);
    return wide;
}

/* The path in the program's own character set; a name it cannot say goes by its short form. */
static int narrowed(const WCHAR *path, char *to, int room)
{
    WCHAR short_form[MAX_PATH];
    BOOL lost = FALSE;
    int n = WideCharToMultiByte(CP_ACP, 0, path, -1, to, room, NULL, &lost);
    if (lost && GetShortPathNameW(path, short_form, MAX_PATH))
        n = WideCharToMultiByte(CP_ACP, 0, short_form, -1, to, room, NULL, NULL);
    return n;
}

/* As [`as_list`] in the program's own character set. */
static char *as_list_a(const struct answer *a, BOOL many, UINT *length)
{
    char *list = take((a->count + 1) * MAX_PATH * 2), *to = list;
    const WCHAR *path = a->paths;
    UINT skip = lstrlenW(ROOT), i;
    if (!list) return NULL;
    if (many) {
        to += narrowed(ROOT, to, MAX_PATH) - 1;
        to[-1] = 0;
    }
    for (i = 0; i < (many ? a->count : 1); i++, path += lstrlenW(path) + 1) {
        int n = narrowed(path, to, MAX_PATH * 2);
        if (many) MoveMemory(to, to + skip, n -= skip);
        to += n;
    }
    *length = (UINT)(to - list);
    return list;
}

static BOOL give_a(OPENFILENAMEA *o, const char *list, UINT length, BOOL many)
{
    const char *name = many ? list + lstrlenA(list) + 1 : list, *dot = NULL, *c;
    for (c = name; !many && *c; c = CharNextA(c)) if (*c == '\\') name = c + 1;
    for (c = name; !many && *c; c = CharNextA(c)) if (*c == '.' && c[1]) dot = c + 1;
    if (!o->lpstrFile || o->nMaxFile < length) {
        if (o->lpstrFile && o->nMaxFile > 1) *(WORD *)o->lpstrFile = (WORD)length;
        last_error = FNERR_BUFFERTOOSMALL;
        return FALSE;
    }
    CopyMemory(o->lpstrFile, list, length);
    o->nFileOffset = (WORD)(name - list);
    o->nFileExtension = dot ? (WORD)(dot - list) : 0;
    if (o->lpstrFileTitle && o->nMaxFileTitle) lstrcpynA(o->lpstrFileTitle, name, o->nMaxFileTitle);
    o->Flags &= ~(OFN_READONLY | OFN_EXTENSIONDIFFERENT);
    return TRUE;
}

static BOOL dialog_a(OPENFILENAMEA *o, BOOL save)
{
    BOOL several = !save && (o->Flags & OFN_ALLOWMULTISELECT) && (o->Flags & OFN_EXPLORER), ok = FALSE;
    WCHAR *name = save ? widened(o->lpstrFile) : NULL, *standard = widened(o->lpstrDefExt);
    struct answer a = ask_for(o->hwndOwner, save, several, name, standard, NULL);
    UINT length = 0;
    char *list;
    leave(name);
    leave(standard);
    if (a.what == NOT_ASKED) {
        BOOL (WINAPI *own)(OPENFILENAMEA *) = (void *)wine(save ? "GetSaveFileNameA" : "GetOpenFileNameA");
        return own ? own(o) : FALSE;
    }
    if (a.what == CHOSEN && (list = as_list_a(&a, several && a.count > 1, &length))) {
        /* a list ends with an empty name (the memory is zero there) */
        ok = give_a(o, list, length + (several ? 1 : 0), several && a.count > 1);
        leave(list);
    }
    leave(a.paths);
    return ok;
}

BOOL WINAPI GetOpenFileNameW(OPENFILENAMEW *o) { return o && dialog_w(o, FALSE); }
BOOL WINAPI GetSaveFileNameW(OPENFILENAMEW *o) { return o && dialog_w(o, TRUE); }
BOOL WINAPI GetOpenFileNameA(OPENFILENAMEA *o) { return o && dialog_a(o, FALSE); }
BOOL WINAPI GetSaveFileNameA(OPENFILENAMEA *o) { return o && dialog_a(o, TRUE); }

DWORD WINAPI CommDlgExtendedError(void)
{
    DWORD (WINAPI *own)(void) = (void *)wine("CommDlgExtendedError");
    return last_error ? last_error : own ? own() : 0;
}

/* --- FileOpenDialog, FileSaveDialog ------------------------------------------------------------ */

/* Wine's own object does everything but showing the dialog and saying what was chosen. */
struct dialog {
    IFileOpenDialog iface; /* the first 27 entries are those of IFileSaveDialog too */
    LONG refs;
    BOOL save;
    IFileDialog *own;
    IFileOpenDialog *own_open;
    IFileSaveDialog *own_save;
    IFileDialogEvents *sinks[MAX_SINKS];
    WCHAR *standard, *pattern;
    struct answer answer;
};

static struct dialog *of(IFileOpenDialog *i) { return (struct dialog *)i; }

static WCHAR *copied(const WCHAR *text)
{
    WCHAR *copy = text ? take((lstrlenW(text) + 1) * sizeof(WCHAR)) : NULL;
    if (copy) lstrcpyW(copy, text);
    return copy;
}

static ULONG WINAPI d_AddRef(IFileOpenDialog *i) { return InterlockedIncrement(&of(i)->refs); }

static ULONG WINAPI d_Release(IFileOpenDialog *i)
{
    struct dialog *d = of(i);
    ULONG refs = InterlockedDecrement(&d->refs);
    int n;
    if (refs) return refs;
    for (n = 0; n < MAX_SINKS; n++) if (d->sinks[n]) IFileDialogEvents_Release(d->sinks[n]);
    if (d->own_open) IFileOpenDialog_Release(d->own_open);
    if (d->own_save) IFileSaveDialog_Release(d->own_save);
    IFileDialog_Release(d->own);
    leave(d->standard);
    leave(d->pattern);
    leave(d->answer.paths);
    leave(d);
    return 0;
}

static HRESULT WINAPI d_QueryInterface(IFileOpenDialog *i, REFIID iid, void **out)
{
    struct dialog *d = of(i);
    BOOL mine = IsEqualIID(iid, &IID_IUnknown) || IsEqualIID(iid, &IID_IModalWindow) || IsEqualIID(iid, &IID_IFileDialog)
        || IsEqualIID(iid, d->save ? &IID_IFileSaveDialog : &IID_IFileOpenDialog);
    if (!out) return E_POINTER;
    if (!mine) return IFileDialog_QueryInterface(d->own, iid, out);
    *out = i;
    d_AddRef(i);
    return S_OK;
}

static HRESULT WINAPI d_Show(IFileOpenDialog *i, HWND owner)
{
    const HRESULT cancelled = HRESULT_FROM_WIN32(ERROR_CANCELLED);
    struct dialog *d = of(i);
    FILEOPENDIALOGOPTIONS options = 0;
    WCHAR *name = NULL;
    int n;
    IFileDialog_GetOptions(d->own, &options);
    leave(d->answer.paths);
    ZeroMemory(&d->answer, sizeof(d->answer));
    if (options & FOS_PICKFOLDERS) return IFileDialog_Show(d->own, owner);
    if (d->save) IFileDialog_GetFileName(d->own, &name);
    d->answer = ask_for(owner, d->save, !d->save && (options & FOS_ALLOWMULTISELECT), name, d->standard, d->pattern);
    CoTaskMemFree(name);
    if (d->answer.what == NOT_ASKED) return IFileDialog_Show(d->own, owner);
    if (d->answer.what != CHOSEN) return cancelled;
    IFileDialog_SetFileName(d->own, last_part(d->answer.paths));
    for (n = 0; n < MAX_SINKS; n++)
        if (d->sinks[n] && IFileDialogEvents_OnFileOk(d->sinks[n], (IFileDialog *)i) == S_FALSE) {
            d->answer.what = CANCELLED;
            return cancelled;
        }
    return S_OK;
}

#define PASS(name, takes, gives) static HRESULT WINAPI d_##name takes { return of(i)->own->lpVtbl->name gives; }
PASS(SetFileTypeIndex, (IFileOpenDialog *i, UINT index), (of(i)->own, index))
PASS(GetFileTypeIndex, (IFileOpenDialog *i, UINT *index), (of(i)->own, index))
PASS(SetOptions, (IFileOpenDialog *i, FILEOPENDIALOGOPTIONS o), (of(i)->own, o))
PASS(GetOptions, (IFileOpenDialog *i, FILEOPENDIALOGOPTIONS *o), (of(i)->own, o))
PASS(SetDefaultFolder, (IFileOpenDialog *i, IShellItem *item), (of(i)->own, item))
PASS(SetFolder, (IFileOpenDialog *i, IShellItem *item), (of(i)->own, item))
PASS(GetFolder, (IFileOpenDialog *i, IShellItem **item), (of(i)->own, item))
PASS(SetFileName, (IFileOpenDialog *i, const WCHAR *name), (of(i)->own, name))
PASS(GetFileName, (IFileOpenDialog *i, WCHAR **name), (of(i)->own, name))
PASS(SetTitle, (IFileOpenDialog *i, const WCHAR *title), (of(i)->own, title))
PASS(SetOkButtonLabel, (IFileOpenDialog *i, const WCHAR *label), (of(i)->own, label))
PASS(SetFileNameLabel, (IFileOpenDialog *i, const WCHAR *label), (of(i)->own, label))
PASS(AddPlace, (IFileOpenDialog *i, IShellItem *item, FDAP where), (of(i)->own, item, where))
PASS(Close, (IFileOpenDialog *i, HRESULT with), (of(i)->own, with))
PASS(SetClientGuid, (IFileOpenDialog *i, REFGUID guid), (of(i)->own, guid))
PASS(ClearClientData, (IFileOpenDialog *i), (of(i)->own))
PASS(SetFilter, (IFileOpenDialog *i, IShellItemFilter *filter), (of(i)->own, filter))

static HRESULT WINAPI d_SetFileTypes(IFileOpenDialog *i, UINT count, const COMDLG_FILTERSPEC *types)
{
    struct dialog *d = of(i);
    leave(d->pattern);
    d->pattern = count && types ? copied(types[0].pszSpec) : NULL;
    return IFileDialog_SetFileTypes(d->own, count, types);
}

static HRESULT WINAPI d_SetDefaultExtension(IFileOpenDialog *i, const WCHAR *standard)
{
    struct dialog *d = of(i);
    leave(d->standard);
    d->standard = copied(standard);
    return IFileDialog_SetDefaultExtension(d->own, standard);
}

/* Kept here too: Wine's object shows no dialog whose events they would hear. */
static HRESULT WINAPI d_Advise(IFileOpenDialog *i, IFileDialogEvents *sink, DWORD *cookie)
{
    struct dialog *d = of(i);
    HRESULT hr = IFileDialog_Advise(d->own, sink, cookie);
    if (SUCCEEDED(hr) && *cookie && *cookie <= MAX_SINKS && !d->sinks[*cookie - 1]) {
        IFileDialogEvents_AddRef(sink);
        d->sinks[*cookie - 1] = sink;
    }
    return hr;
}

static HRESULT WINAPI d_Unadvise(IFileOpenDialog *i, DWORD cookie)
{
    struct dialog *d = of(i);
    if (cookie && cookie <= MAX_SINKS && d->sinks[cookie - 1]) {
        IFileDialogEvents_Release(d->sinks[cookie - 1]);
        d->sinks[cookie - 1] = NULL;
    }
    return IFileDialog_Unadvise(d->own, cookie);
}

/* An item is made of a file that is there, and a new one to save into is not: it is there for that moment. */
static HRESULT item_of(const struct dialog *d, IShellItem **item)
{
    const WCHAR *path = d->answer.paths;
    HANDLE made = d->save ? CreateFileW(path, GENERIC_WRITE, 0, NULL, CREATE_NEW, 0, NULL) : INVALID_HANDLE_VALUE;
    HRESULT hr = SHCreateItemFromParsingName(path, NULL, &IID_IShellItem, (void **)item);
    if (made != INVALID_HANDLE_VALUE) {
        CloseHandle(made);
        DeleteFileW(path);
    }
    return hr;
}

static HRESULT WINAPI d_GetResult(IFileOpenDialog *i, IShellItem **item)
{
    return of(i)->answer.what == CHOSEN ? item_of(of(i), item) : IFileDialog_GetResult(of(i)->own, item);
}

static HRESULT WINAPI d_GetCurrentSelection(IFileOpenDialog *i, IShellItem **item)
{
    return of(i)->answer.what == CHOSEN ? item_of(of(i), item) : IFileDialog_GetCurrentSelection(of(i)->own, item);
}

static HRESULT WINAPI d_GetResults(IFileOpenDialog *i, IShellItemArray **items)
{
    struct dialog *d = of(i);
    const WCHAR *path = d->answer.paths;
    LPITEMIDLIST *ids;
    HRESULT hr = E_OUTOFMEMORY;
    UINT n;
    if (d->answer.what != CHOSEN) return IFileOpenDialog_GetResults(d->own_open, items);
    if (!(ids = take(d->answer.count * sizeof(*ids)))) return hr;
    for (n = 0; n < d->answer.count; n++, path += lstrlenW(path) + 1) {
        hr = SHParseDisplayName(path, NULL, &ids[n], 0, NULL);
        if (FAILED(hr)) break;
    }
    if (n == d->answer.count) hr = SHCreateShellItemArrayFromIDLists(n, (LPCITEMIDLIST *)ids, items);
    while (n--) CoTaskMemFree(ids[n]);
    leave(ids);
    return hr;
}

static HRESULT WINAPI d_GetSelectedItems(IFileOpenDialog *i, IShellItemArray **items)
{
    return of(i)->answer.what == CHOSEN ? d_GetResults(i, items) : IFileOpenDialog_GetSelectedItems(of(i)->own_open, items);
}

#define SAVES(name, takes, gives) static HRESULT WINAPI s_##name takes { return of((void *)i)->own_save->lpVtbl->name gives; }
SAVES(SetSaveAsItem, (IFileSaveDialog *i, IShellItem *item), (of((void *)i)->own_save, item))
SAVES(SetProperties, (IFileSaveDialog *i, IPropertyStore *store), (of((void *)i)->own_save, store))
SAVES(SetCollectedProperties, (IFileSaveDialog *i, IPropertyDescriptionList *list, WINBOOL standard),
      (of((void *)i)->own_save, list, standard))
SAVES(GetProperties, (IFileSaveDialog *i, IPropertyStore **store), (of((void *)i)->own_save, store))
SAVES(ApplyProperties, (IFileSaveDialog *i, IShellItem *item, IPropertyStore *store, HWND window,
      IFileOperationProgressSink *sink), (of((void *)i)->own_save, item, store, window, sink))

#define COMMON(P) P d_QueryInterface, P d_AddRef, P d_Release, P d_Show, P d_SetFileTypes, P d_SetFileTypeIndex, \
    P d_GetFileTypeIndex, P d_Advise, P d_Unadvise, P d_SetOptions, P d_GetOptions, P d_SetDefaultFolder, P d_SetFolder, \
    P d_GetFolder, P d_GetCurrentSelection, P d_SetFileName, P d_GetFileName, P d_SetTitle, P d_SetOkButtonLabel, \
    P d_SetFileNameLabel, P d_GetResult, P d_AddPlace, P d_SetDefaultExtension, P d_Close, P d_SetClientGuid, \
    P d_ClearClientData, P d_SetFilter
static IFileOpenDialogVtbl open_vtbl = { COMMON(), d_GetResults, d_GetSelectedItems };
static IFileSaveDialogVtbl save_vtbl = { COMMON((void *)), s_SetSaveAsItem, s_SetProperties, s_SetCollectedProperties,
    s_GetProperties, s_ApplyProperties };

/* --- the objects' factory ------------------------------------------------------------------------ */

typedef HRESULT (WINAPI *class_object)(REFCLSID, REFIID, void **);

struct factory { IClassFactory iface; BOOL save; };

static HRESULT WINAPI f_QueryInterface(IClassFactory *i, REFIID iid, void **out)
{
    if (!out) return E_POINTER;
    *out = IsEqualIID(iid, &IID_IUnknown) || IsEqualIID(iid, &IID_IClassFactory) ? i : NULL;
    return *out ? S_OK : E_NOINTERFACE;
}
static ULONG WINAPI f_AddRef(IClassFactory *i) { (void)i; return 2; }
static ULONG WINAPI f_Release(IClassFactory *i) { (void)i; return 1; }
static HRESULT WINAPI f_LockServer(IClassFactory *i, WINBOOL lock) { (void)i; (void)lock; return S_OK; }

static HRESULT own_object(struct dialog *d)
{
    class_object own = (class_object)(void *)wine("DllGetClassObject");
    IClassFactory *factory = NULL;
    HRESULT hr;
    if (!own) return CLASS_E_CLASSNOTAVAILABLE;
    hr = own(d->save ? &CLSID_FileSaveDialog : &CLSID_FileOpenDialog, &IID_IClassFactory, (void **)&factory);
    if (FAILED(hr)) return hr;
    hr = IClassFactory_CreateInstance(factory, NULL, &IID_IFileDialog, (void **)&d->own);
    IClassFactory_Release(factory);
    if (FAILED(hr)) return hr;
    return d->save ? IFileDialog_QueryInterface(d->own, &IID_IFileSaveDialog, (void **)&d->own_save)
                   : IFileDialog_QueryInterface(d->own, &IID_IFileOpenDialog, (void **)&d->own_open);
}

static HRESULT WINAPI f_CreateInstance(IClassFactory *i, IUnknown *outer, REFIID iid, void **out)
{
    struct dialog *d;
    HRESULT hr;
    if (outer) return CLASS_E_NOAGGREGATION;
    if (!(d = take(sizeof(*d)))) return E_OUTOFMEMORY;
    d->save = ((struct factory *)i)->save;
    if (FAILED(hr = own_object(d))) {
        if (d->own) IFileDialog_Release(d->own);
        leave(d);
        return hr;
    }
    d->iface.lpVtbl = d->save ? (void *)&save_vtbl : &open_vtbl;
    d->refs = 1;
    hr = d_QueryInterface(&d->iface, iid, out);
    d_Release(&d->iface);
    return hr;
}

static IClassFactoryVtbl factory_vtbl = { f_QueryInterface, f_AddRef, f_Release, f_CreateInstance, f_LockServer };
static struct factory open_factory = { { &factory_vtbl }, FALSE }, save_factory = { { &factory_vtbl }, TRUE };

HRESULT WINAPI DllGetClassObject(REFCLSID clsid, REFIID iid, void **out)
{
    class_object own = (class_object)(void *)wine("DllGetClassObject");
    if (IsEqualGUID(clsid, &CLSID_FileOpenDialog)) return f_QueryInterface(&open_factory.iface, iid, out);
    if (IsEqualGUID(clsid, &CLSID_FileSaveDialog)) return f_QueryInterface(&save_factory.iface, iid, out);
    return own ? own(clsid, iid, out) : CLASS_E_CLASSNOTAVAILABLE;
}

BOOL WINAPI DllMain(HINSTANCE self, DWORD why, void *reserved)
{
    (void)reserved;
    if (why == DLL_PROCESS_ATTACH) DisableThreadLibraryCalls(self);
    return TRUE;
}
