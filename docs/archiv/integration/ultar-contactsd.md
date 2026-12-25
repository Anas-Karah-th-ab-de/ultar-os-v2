# ultar-contactsd – the contacts of the person

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-05 · checked against `main` 4eee87dd · Evidence: Linux (tests with the real broker and the real program, 2026-12-02); in the image build, a run on the device not recorded

## Purpose

The service `ultar-contactsd` keeps the contacts of each person of the device and
hands them to exactly the programs the bus policy names. Before it the system had no contacts at
all: the phone app suggested names from the call history only, and an Android app that asked for
contacts was told `unavailable` (`docs/integration/ultar-foreign.md`).

## Structure

```
 phone app (app.phone) ── contacts.list/get/add/update/remove ─┐
                         ◀── contacts.changed ─────────────────┤
                                                               ├─ ultar-contactsd ─ /data/ultar/contacts/<person>.contacts
 Android app ─ line "contacts <offset>" ─ launcher ─ ultar-foreign ── contacts.list ─┘
                                          (asks the person, enforces per app)
```

### Contract (`ultar_bus::messages::contacts`, service name `contacts`)

One contact is one name and one number (a person with two numbers is two contacts).

| Call / topic | Request | Answer |
|---|---|---|
| `contacts.list` | `offset` | `status` (`Ready`, `NoUser`, `Unavailable`), up to 250 contacts by name (without regard to case, then by id), `next` offset or none, `total` |
| `contacts.get` | `id` | the contact or none |
| `contacts.add` | `name`, `number` | `Done(id)`, `Invalid`, `NoUser`, `Full`, `Unavailable` |
| `contacts.update` | `id`, `name`, `number` | `Done(id)`, `Invalid`, `Unknown`, `NoUser`, `Unavailable` |
| `contacts.remove` | `id` | `Done(id)`, `Unknown`, `NoUser`, `Unavailable` |
| `contacts.changed` (topic, not retained) | – | carries nothing: whoever may read asks again. Sent after every change and when the person in front changes |

Limits, checked by the service whatever the caller checked: at most **2000** contacts per person;
a name of 1–96 bytes of UTF-8 without control characters and without spaces at its ends; a number of
1–32 bytes of digits, `+ * # -`, spaces and the letters of the Ultar prefix (`UOS-`), with at least
one digit – what the call service takes as a number. An id is never given to another contact of the
same person. Two contacts may share a name or a number.

### The program

`system/services/ultar-contactsd` (`book.rs`: one person's contacts without the bus; `service.rs`:
the bus side on `ultar-svckit`). Service file `rootfs/etc/ultar/services/contactsd.toml`: started by
the first call of `contacts` (`wake = ["call:contacts", "topic:account.removed"]`, it learns who is
in front from the retained `session.state` before it answers that call) and ended after a minute of
quiet (`idle_stop = 60`); 16 MiB, 16 tasks. When an account is removed it wakes and deletes that
person's contacts (`account.removed`, since 2026-12-25; `architecture/adr-personen.md`).

**Its own user (847), group and bus identity (`system.contactsd`)** – `rootfs/etc/ultar/ids.toml`,
its own sockets at the bus and the log (`services/bus.toml`, `services/logd.toml`:
`/run/ultar/bus/contactsd.sock`, `/run/ultar/log/contactsd.sock`, open to group 847 only) and its own
rule in the policy (registers `contacts`, publishes `contacts.changed`, follows `session.state`,
calls nobody). No other service's process can read the contacts files, and no other identity can
offer `contacts`. The bus broker is a member of one group per service user; the Ultar kernel allows 48
supplementary groups (`kernel/ultar-kern/src/cred.rs`, `MAX_GROUPS`).

### Who uses it

- **Phone app** (`apps/ultar-phone`, `src/contacts.rs`, `src/app_contacts.rs`,
  `src/view/contacts.rs`): the contacts beside the dial pad (wide) or as a page (phone size), a
  search by name or number, a form to add and change, removing after a question, calling a contact
  on the way its number belongs to. A number the person knows shows its name in the history, in the
  suggestion while typing and on the call screens (compared without spaces and dashes; a name the
  call service sent wins). The list is read again after each change and on `contacts.changed`; what
  cannot be read (`NoUser`, `Unavailable`, no service) is said and no list from before is shown. At
  most 200 rows are drawn at once – the search narrows the rest.
- **Android apps** (`ultar-foreign`, `src/contacts.rs`): the provider `BusContacts` asks
  `contacts.list` once per line of an app – after `devices::contacts_answer` decided that this app
  may read (declared in its manifest, the word available, the person's yes; see
  `docs/integration/ultar-foreign.md`). **Read only**: there is no line that writes a contact and
  the policy gives `system.foreign` no call that could.

## Behaviour and limits

- **Personal data, fail closed.** Nobody reads a contact unless the bus policy
  (`rootfs/etc/ultar/bus-policy.toml`) names the caller and the call: the phone app (`app.phone`:
  all five calls and the topic) and the service for apps from other systems (`system.foreign`:
  `contacts.list` only – it can never add, change or remove). Every other identity is refused by
  the broker before the service sees the call. The directory is the service's alone (0700, files
  0600); the service has no kernel right, no group besides its own, no network and no other file.
- **Per person.** The contacts belong to the person in front (`session.state`, retained). With
  nobody in front the list answers `NoUser` and nothing can be stored; another person sees their
  own contacts, never the first person's. An account name that is no plain file name
  (`[a-z0-9_-]{1,32}`, no leading `-`) counts as nobody – nothing outside the directory is read.
- **Durable before "done".** A change is made on a copy, written to a temporary file in the same
  directory, synced, renamed over the old file, the directory synced – and only then kept and
  answered `Done` (`ultar_svckit::store`: magic, length, CRC-32). A power loss leaves the old or the
  new file. A file that is cut, changed or does not pass the checks of the contract is **never
  overwritten and never listed**: that person's contacts answer `Unavailable` until the file is
  repaired; other people are not affected.
- **Nothing invented.** A contact is what the person typed in the phone app. Nothing is imported,
  synchronised or sent anywhere.

Not built: several numbers, e-mail, picture or groups per contact; import/export (vCard, SIM); the call
service filling `name` itself (missed-call notifications on the lock screen still show the number);
contacts in the helper or the shell's search (neither may call the service); synchronisation between
the person's devices; a write path for Android apps.

## Verification

Tests in the tree, last recorded run 2026-12-02 on Linux (`cargo test`); not run again on 2026-12-05:

- `ultar-bus`: the contract (round trip, a full page fits a frame, names and numbers).
- `ultar-contactsd`, unit: add, update, remove, order, ids, the limit of 2000, pages, what cannot
  be stored changes nothing, a book from disk is checked (ids, names, numbers, size).
- `ultar-contactsd`, with the real broker and the real program (`tests/process.rs`,
  `tests/woken.rs`): nobody in front; two people; a name that is no file name; the rights of
  `app.phone`, `system.foreign` (list only, every other call and the topic refused) and an app
  without a rule; what was answered `Done` is there after `kill -9`; files 0600; a damaged file is
  reported, not listed and byte for byte untouched; 270 contacts in two pages; woken by a call three
  times in a row, leaving after quiet with exit code 0 and keeping what was stored.
- `ultar-phone`: model, the port's paging and errors, the form's rules (unit); `tests/contacts.rs`
  with real pointer and key input on the built tree: open, add, refuse what cannot be stored,
  change, remove after the question, call, names in history / suggestion / ringing call, search,
  the states without contacts, the phone-size page, every text in ar/en/de.
- The shipped policy and service files: `ultar-busd` (the service's own sockets and group, its rule:
  nobody else – the calendar service included – registers, publishes, follows or calls `contacts`),
  `ultar-init` and `ultar-logd` tests.

Not checked:

- On a device: the service started by `ultar-init` as user 847 on the Ultar kernel, woken by the phone app's first
  call there, `/data/ultar/contacts` created with the right owner. `tools/vm/make-vmware.sh` builds the program and
  ships its service file (`PROGRAMS`, `SERVICES_UP`).
- The phone app's contacts on a real screen (no screenshot was looked at; the layout follows the
  history's and is not on the design boards, `docs/ui/CLICKS.md` has no rows for it).
- A real Android app reading contacts (see `ultar-foreign.md`).

## Open

- see OFFEN-PLAN 1.2b – services waking and sleeping on the device.
- see OFFEN-PLAN 3.1 – a real Android app on the Ultar kernel (reads contacts through `ultar-foreign`).
- see OFFEN-PLAN 1.3.
