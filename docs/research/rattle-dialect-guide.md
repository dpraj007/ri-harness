# Rattle Rust-dialect guide for a dual build (rustc + Rattle)

This guide is for Ri. Ri's source has to compile with stable `rustc`/`cargo` and also with Rattle's Rust dialect. Read `rattle-notes.md` first; this guide does not repeat it.

All paths are relative to the root of the anthropics/rattle clone (the folder that holds `rattle/`, `antt/`, `skills/`). A trailing `:N` is a line number. "unconfirmed" means I could not find the claim in the source or tests. Nothing was built or run: every verdict comes from reading docs, the compiler, the library and the test programs.

---

## 1. Dialect rules

### 1.1 How the dialect is chosen

- **Per file for `.rs`.** A file whose name ends in `.rs` is in the dialect with no attribute (`rattle/tests/dialect/README.md:9`). It covers only that file: a `.rt` submodule of it is plain Rattle (`:11`).
- **Per module subtree for `#![dialect(Rust)]`.** In a `.rt` module with that attribute, every submodule is in the dialect too, unless one says `#![dialect(Rattle)]` (`:3`).
- **`mod name;`** finds `name.rt`, `name.rs` or `name/mod.rs`. Having two of them is an error (`:9`). `#[path]` in a `.rs` file must stay inside the folder of the crate root, and the file it reaches is read as `.rs` (`:9`).
- **What a `.rs` file cannot contain:** a contract, ghost code, or a `#![dialect(..)]` attribute. Marks such as `#[total]` count as contracts (`:12`).
- **For Ri: use `.rs` files only and never write `#![dialect(Rust)]`.** rustc rejects that attribute, and a `.rs` file is not allowed to carry it anyway.
- **A `.rs` crate root makes the whole crate "unconfined",** which means it may print and do IO anywhere (`:13`; `rattle/docs/REFERENCE.md:139`). It also makes `core` and `alloc` both name `std` (`rattle/tests/dialect/README.md:17`).
- **A leading BOM or `#!` line is ignored** (`:16`).

### 1.2 What the dialect changes from plain `.rt`

Source: the settings table at `rattle/tests/dialect/README.md:41-67`.

| Setting | Effect in `.rs` | Plain `.rt` instead |
|---|---|---|
| `implicit_drop` | Every type you declare can be dropped, and `T: Drop` bounds are implicit | Linear types; you must write `#[derive(Drop)]` and `T: Drop` |
| `implicit_unconditional` | `F: Fn()` can be called with no proof obligation | You must add `F: Unconditional` |
| `checked_operations` | `+ - * / % << >>` and `a[i]` check at run time and abort; `&s[i..j]` becomes `s.get(i..j).unwrap()` | A proof obligation, with no run-time check |
| `lossy_casts` | `as` between integers truncates; float to int saturates (`:3`) | You must prove the value fits |
| `constants_as_methods` | `const N: usize;` allowed in a trait | — |
| `unsized_syntax` | `?Sized`, `impl X for str`/`[T]`, `type Target = str` are accepted but rewritten (`:59-63`) | — |
| `loose_comparisons` | `PartialEq`/`Ord`/`Hash`, `HashMap`, `sort` are the law-free `std::lang::rust` versions | Lawful traits; handwritten impls need proofs |
| `resetting_patterns` | Rust 2024 default binding modes | — |
| `unconfined_by_default` | A `main` with no clause may print | `#[unconfined]` needed |

Further differences:

- **Floats:** in the dialect `f64` arithmetic may produce NaN (`:69`). In plain Rattle each float operation needs a "not NaN" proof (`rattle/docs/GUIDE.md:209`).
- **Panics abort.** Nothing unwinds, no destructor runs, and the process dies by `SIGILL` (exit status 132 in a shell). A stack overflow dies silently by `SIGTRAP` (`rattle/docs/REFERENCE.md:436-440`).
  - `panic!`/`assert!` print their message, and `expect`/`unwrap` show the value, only in an unconfined crate. That is true for Ri, whose roots are `.rs` (`rattle/library/std/README.md:96`).
  - `catch_unwind` never returns `Err` (`:97`).
- **No unsized types.** `str`, `[T]` and `dyn Trait` are not types. `&str`, `&[T]` and `Box<dyn T>` are two-word library structs (`rattle/docs/GUIDE.md:244-246`; `rattle/tests/dialect/README.md:85-91`).
- **Generics are compiled once by default and laid out at run time.** Type nesting is limited to depth 128 (`--max-type-depth`). Code that exceeds it aborts while running, not while compiling (`rattle/docs/REFERENCE.md:442-448`).
- **Edition:** `.rs` files get the 2024 rules unless `--edition CRATE/YEAR` says otherwise (`rattle/tests/dialect/README.md:33`). Use `edition = "2024"` in Cargo too, so temporaries and captures behave the same.
- **`cfg`:** a `.rs` file can use `cfg`, `cfg_attr` and `cfg!`. The target is fixed: `unix`, `target_os = "linux"`, `target_arch = "x86_64"`, `target_pointer_width = "64"`, `panic = "abort"`.
  - Careful: `target_env` and `target_abi` are `""` under Rattle, so `cfg(target_env = "gnu")` is **false** there, unlike in rustc (`rattle/compiler/syntax/expand/src/conditions.rt:135-154`).
  - Features come from `--feature CRATE/NAME` (CLI) or `crate_features` (Bazel) (`rattle/tests/dialect/README.md:23`; `rattle/compiler/cli/src/arguments.rt:47`).
- **`env!` / `option_env!`** read only `--env CRATE/NAME=VALUE` or Bazel's `crate_env`, never Cargo's variables (`rattle/tests/dialect/README.md:25`). So `env!("CARGO_PKG_VERSION")` fails under Rattle unless you pass it with `--env`.
- **`debug_assertions` is on unless you pass `--no-debug-assertions CRATE`**, even at `-O3` (`rattle/compiler/cli/src/arguments.rt:48-50`; `rattle/tests/dialect/README.md:23`).
- **Lints do not exist.** `allow`/`deny` are erased (`:29`).

### 1.3 Proved vs unproved for a `.rs` crate

- **Unproved works, with or without Bazel.** `rattle build --unproved` (`rattle/README.md:40-51`) or `proved = False` (`rattle/docs/GUIDE.md:33`). The `build` and `link` steps *require* `--unproved` (`rattle/compiler/cli/src/arguments.rt:37`).
  - Nothing is then guaranteed: "even safe code can corrupt memory" (`rattle/README.md:42`). Section 3 lists the known ways that happens.
- **Proved with zero contracts is possible for pure code.** All of `rattle/tests/first_programs/*` get a verdict with no contract and no handwritten proof (`rattle/tests/first_programs/README.md:5`), and most `tests/dialect` folders are proved (`rattle/tests/dialect/README.md:340`). Limits:
  - Some safe code gets no generated proof, or gets "compiler bug: the proof generated .. doesn't check" (`rattle/docs/REFERENCE.md:523-524`).
  - Very large crates can exceed AnTT's step limit (`:528`).
  - A crate with `extern "C"` needs `proved = False` or axioms (`rattle/bazel/rules.bzl:484`).
  - Proved builds go through Bazel or the `contracts`/`theorem`/`verdict` steps, never `rattle build`.
- **Practical answer for Ri:** ship unproved. Optionally try a proved Bazel build of the pure crates (`ri_json`, `ri_sse`) as an extra check later.

---

## 2. Supported vs unsupported Rust: checklist

Verdicts: **works** means present in the library *and* used by a dialect test program. **works\*** means present in the library, with only plain-`.rt` or no test use, or with a caveat. **unsupp** means unsupported. **unconf** means unconfirmed.

"lib:" points to the definition. "test:" points to a program that uses it. Library paths are under `rattle/library/`; test paths are under `rattle/tests/`.

### 2.1 Language

| Item | Verdict | Evidence / caveat |
|---|---|---|
| `&str` / `&[u8]` params, `&s[a..b]`, `&v[..n]` | works | Dialect rewrites slicing to `get(..).unwrap()` and panics on a bad range or a non-char boundary (`dialect/README.md:55`). Refused: `let _ = list[n..]`, and indexing by a value that only later code shows to be a range (`:201`). |
| `&string[..]` on a `String` | works\* | "a `String` isn't `Deref` or `Index<RangeFull>`" to lookup (`dialect/README.md:100`). Write `s.as_str()` / `v.as_slice()` when a method must see the slice. |
| structs/enums with data, tuple structs | works | every `first_programs/*` |
| `match` with guards and nested patterns, `matches!` | works | test: `dialect/patterns/`, `ffi/environment/src/main.rt:16`. A guard that lends a `ref mut` slice is refused (`dialect/README.md:204`). |
| `if let`, `while let`, let-else, let chains (`if let .. && let ..`) | works | let-else in 13 dialect tests, e.g. `dialect/joins/src/main.rs`. Let chains: the compiler itself uses them (`compiler/syntax/expand/src/conditions.rt:170`); rustc needs 1.88+. |
| `impl` blocks, traits, generic bounds, `where` | works | many caveats on lookup (§3.1) |
| trait objects `Box<dyn T>`, `&dyn T` | works | 27 / 18 dialect tests (`dialect/objects/`, `dialect/boxed_number/`). No `impl Trait for dyn A` (`:231`); a `dyn` of a trait whose method has `Self` in a parameter is accepted but limited (`:295`). |
| `Rc<RefCell<dyn T>>` | works | test: `library/pointers/borrowed_objects.rs:74` |
| closures in variables, `impl Fn`, capturing, `move` | works\* | `dialect/expected_closures/`, `dialect/cloned_closures/`. Write closure parameter types for text/slices (`:218`). A closure under `&self` that reads `self.text[..n]` captures all of `*self` (`:175`). |
| iterators: map/filter/enumerate/zip/rev/collect/any/all/position/fold | works | `dialect/iterators/src/main.rt`, `dialect/tree_model/src/main.rs`. Your own `Iterator` impl may override only `size_hint`, `nth`, `nth_back`, `count`, `last` (`docs/REFERENCE.md` "Other rules"); `fold` is `final` (`dialect/README.md:237`). |
| `for` over ranges, slices, `&vec`, `vec.iter()` | works | `for x in &v` needs the `Global` allocator, which is the default (`library/std/README.md:159`) |
| `?` with custom error enum + `From` impls | works\* | `impl From<` in `dialect/boxed_number/`, `dialect/exports/handlers/`. If nothing fixes the type of `f()?` it is `()`, not `!` (`docs/THREAT_MODEL_DETAILS.md`, "Known bugs"). |
| `Option`/`Result` combinators | works | used throughout the compiler, e.g. `compiler/cli/src/arguments.rt:691` |
| `Box<T>`, recursive enums via `Box` | works\* | Some partial moves and two-field borrows out of a `Box` are refused (`dialect/README.md:165,171`). Fix: `let v = &mut *boxed;`. |
| lifetimes on structs (`struct P<'a>`) | works | 20 dialect tests |
| `const` / `static` items (literals) | works | 49 / 10 dialect tests. A const or static that *calls the library* (`AtomicUsize::new`, `Mutex::new`, `size_of`) or a `thread_local!` needs `const_eval = True` (`docs/REFERENCE.md:46`); how `rattle build` handles that is unconf. A const that depends on a generic parameter is refused (`dialect/README.md:239`). No `static mut` (`docs/REFERENCE.md:520`). |
| `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]` | works\* | `dialect/loose/`, `dialect/queries/`, `dialect/conditions/`. A derived `partial_cmp` calls `cmp`; derived `clone` copies if `Copy` (`dialect/README.md:79,274`). A derived `Hash` hashes variants by position (`:80`). `#[default]` on a variant: only in plain-`.rt` tests (`language/comparisons/src/main.rt`), so unconf in `.rs`. |
| modules across files, `mod x;`, `pub(crate)`, `pub(super)` | works | `dialect/README.md:9`; `pub(crate)` appears in 1,336 files |
| `u8 as char`, `x as usize`, `i64 as u64`, `f64 as i64` | works | `library/net/parsing.rt:49`; `dialect/rules/src/main.rt:52`. Ints truncate, float to int saturates (rustc does the same). |
| `wrapping_*`, `saturating_*`, `checked_*` | works | `dialect/numbers/src/main.rt`, `dialect/tree_model/src/main.rs` |
| `b".."`, `b'x'`, `r#".."#`, `"\u{..}"` | works | byte strings in 10 dialect tests; raw strings in `language/lexical/src/main.rt` |
| labelled loops `'outer: loop` / labelled blocks | works | `dialect/kept_across_loops/src/main.rs`, `dialect/labeled_tails/` |
| `macro_rules!` | works | `dialect/macros/`; limits in `dialect/README.md:142-146,227,241` |
| `include_str!` | works\* | the path must be a literal, not from a macro (`dialect/README.md:224`) |
| `include_bytes!` | unsupp | `docs/REFERENCE.md:520`. Workaround: `include_str!(..).as_bytes()` for text, or read the file at run time. |
| `static mut`, `union`, `repr(packed)`, `asm!`, proc macros, build scripts | unsupp | `docs/REFERENCE.md:520`. Use `Mutex`/`OnceLock`/atomics or pass state explicitly; use no derive crates. |
| `#[repr(C)]` on an enum, 128-bit enum `repr` | unsupp | `docs/REFERENCE.md:520`. Integer `repr(u8/i32..)` on enums is fine (`ffi/values/src/main.rt:24`). |
| async/await | works\* | supported but full of limits (`dialect/README.md:233-256`). Ri should not use it. |
| `#[test]`, `#[cfg(test)]` | works\* | erased from a normal build. See §6. |
| crates.io dependencies | unsupp | no package manager (`docs/GUIDE.md:277`). Every Ri dependency must be your own source. |

### 2.2 `String` / `str` / `Vec<u8>` methods

All of these exist in the library (grep of `rattle/library/**`). "dt" marks those that a dialect test also uses.

| Method | Verdict | Where |
|---|---|---|
| `push`, `push_str`, `with_capacity`, `as_str`, `as_bytes`, `into_bytes`, `insert_str`, `truncate`, `split_off`, `drain`, `retain` | works | `std/src/string.rt:60-151`; `alloc` vec files |
| `Vec::extend_from_slice`, `as_slice`, `as_mut_slice` | works | `third_party/rust/alloc/src/vec/editing.rt:221`; `third_party/rust/alloc/src/vec.rt:189,428`. Note: `Vec` has no `as_ptr` of its own; it comes through `DerefSlice` (`vec.rt:439`). |
| `String::from_utf8(Vec<u8>)`, `str::from_utf8(&[u8])` | works | `std/src/string.rt:87`; `core/src/str/utf8.rt:44` |
| `String::from_utf8_lossy(&[u8]) -> Cow<str>` | works | `third_party/rust/std/src/string/decoding.rt:16`; test `library/parsing/utf8.rt:90`. Its return type is `CowStr`; call `.into_owned()` / `.to_string()`. |
| `chars`, `char_indices`, `bytes`, `lines`, `split`, `split_once`, `splitn`, `split_whitespace` | works (dt) | `third_party/rust/core/src/str/split.rt:31,45`; `.../chars.rt:45` |
| `find`, `rfind`, `contains`, `starts_with`, `ends_with`, `strip_prefix`, `trim`, `trim_start`, `trim_end`, `trim_end_matches`, `replace`, `repeat`, `to_lowercase`, `to_uppercase`, `to_ascii_lowercase`, `eq_ignore_ascii_case`, `is_char_boundary` | works | `core/src/str/search.rt:23,69,140` and others. Patterns allowed: `&str`, `&&str`, `char`, `[char; N]`, `FnMut(char)->bool`, `&String` (`core/src/str/pattern.rt:61-231`; `std/src/string.rt:303`). |
| `to_string`, `to_owned`, `format!` | works | — |
| `parse::<u64>()`, `parse::<i64>()`, `from_str_radix` | works | `core/src/str/parse.rt:23`; test `dialect/numbers/src/main.rt` |
| `parse::<f64>()` | works\* | `core/src/str/parse_float.rt:50`; test `library/parsing/float_rounding.rt` (dialect) |
| `char::from_u32`, `to_digit`, `is_ascii_digit`, `is_whitespace`, `encode_utf8`, `escape_default` | works | core |

### 2.3 Formatting

| Item | Verdict | Evidence / caveat |
|---|---|---|
| `format!`/`println!`/`eprintln!` with `{}`, `{:?}`, `{name}`, `{:>8}`, `{:<8}`, `{:08}`, `{:02x}`, `{:.2}` | works | `{:.N}` in `first_programs/lunar_lander/`, `fraction_arithmetic/`; width in `dialect/objects/writers/`; `{:08}`/`{:02x}` in `library/floats/narrow.rt`. A width over 65,535 from an argument pads and does not panic (`library/std/README.md:90`). The format string must be a literal or `concat!` (`:91`). |
| f64 `Display` | works\* | shortest round-trip digits (`library/formatting/numbers/shortest.rt`). The exact text of `{:?}` for floats, `Duration` and std types may differ from rustc (`library/std/README.md:24,92`). **Never compare Debug output of std types in tests.** |
| `write!`/`writeln!` into a `String` (`std::fmt::Write`) | works\* | `impl Write for String` at `third_party/rust/std/src/fmt.rt:271`. A `Display` impl's output is gathered whole before your writer sees it (`dialect/README.md:278`). |
| `write!` to `io::stdout()` / `io::Write` | works | `third_party/rust/std/src/io.rt:50`; `std/src/io/streams.rt` (`write_fmt` on handles). `write_fmt` is final; no `Write` impl may override it (`library/std/README.md:107`). |
| `impl Display`/`Debug` for your types | works | — |
| `dbg!` | works\* | prints no location (`library/std/README.md:92`) |

### 2.4 std APIs

| Item | Verdict | Where / caveat |
|---|---|---|
| `std::process::exit(i32)` | works | `third_party/rust/std/src/process.rt`; test `library/process/exit.rt`. Flushes stdout (`library/std/README.md:106`). |
| `std::process::Command`, `Child`, `Stdio` | **unsupp** | "There is no `Command`" (`library/std/README.md:122`). Use the FFI recipe in §4. |
| `std::env::args()` | works | `std/src/env.rt:41`; `Args::next` may panic on non-UTF-8 input (`library/std/README.md:117`), as in rustc |
| `std::env::var`, `vars`, `vars_os`, `current_dir`, `temp_dir`, `home_dir` | works | `std/src/env.rt:21-61`; `std/src/env/strings.rt:70-158`. `vars()` panics on a non-UTF-8 entry (`:147`), as in rustc. The environment is a copy taken at start (`compiler/backend/abi/ffi/README.md:91`). |
| `std::env::set_var` / `remove_var` | **unsupp** | "Nothing sets an environment variable" (`library/std/README.md:117`). Keep overrides in a `HashMap` and pass them as envp to the child (§4). |
| `io::stdin().read_line`, `.lock().lines()`, `read_to_end`, `read_to_string` | works | `std/src/io/input.rt:20-63,150`; test `library/io/streams.rt` |
| `io::stdout().write_all`, `.flush()`, `.lock()`, `stderr()` | works | `std/src/io/streams.rt` writer macro. Stdout is line-buffered only under an unconfined `main` with no clause; an abort (bad index, overflow) loses an unfinished line (`library/std/README.md:106`). |
| `BufReader`, `BufWriter`, `LineWriter`, `Cursor`, `io::copy`, `io::Error::new/other`, `ErrorKind`, `raw_os_error`, `from_raw_os_error` | works\* | `third_party/rust/std/src/io.rt:41-57`; `.../io/error.rt:92,113,124,166`. `io::Error::new` keeps only the error's *text*, so there is no `get_ref`/`into_inner` (`library/std/README.md:108`). Error message texts come from LLVM libc; match on `kind()`/`raw_os_error()` (`:104`). |
| `io::Error::last_os_error()` | **unsupp** | not found anywhere in `rattle/library`. Workaround: `from_raw_os_error(unsafe { *__errno_location() })` (§4). |
| `std::io::pipe()` → `(PipeReader, PipeWriter)` | works | `std/src/io/pipe.rt:20-30` (uses `pipe2(.., O_CLOEXEC)`); test `library/io/pipes.rt`. Also stable in rustc since 1.87. |
| `std::fs::{read, read_to_string, write}` | works | `std/src/fs.rt:51-71`; test `files/src/main.rt` (dialect) |
| `OpenOptions::new().append(true).create(true).open()` | works | `third_party/rust/std/src/fs/options.rt:57-103` |
| `create_dir_all`, `metadata`, `read_dir`, `remove_file`, `rename`, `copy`, `exists` | works | `third_party/rust/std/src/fs/tree.rt:33`, `.../metadata.rt:13`, `.../directory.rt:40`; `std/src/fs/remove.rt:14`, `std/src/fs/rename.rt:12`. Only unconfined code can drop a `ReadDir` (`library/std/README.md:115`); a `.rs` crate is unconfined. |
| `Path`, `PathBuf` (`join`, `push`, `parent`, `file_name`, `extension`, `exists`, `is_file`, `is_dir`, `canonicalize`, `display`, `to_str`, `components`) | works\* | `third_party/rust/std/src/path.rt`, `.../path/queries.rt:40-103`. `&Path` is the struct `RefPath`; `AsRef<Path>` is the trait `AsPath` (`library/std/README.md:113`). An order between `&Path` and `PathBuf` is refused (`dialect/README.md:196`). |
| `TcpStream::connect`, `connect_timeout`, `Read`/`Write` (also for `&TcpStream`), `set_read_timeout`, `set_write_timeout`, `shutdown`, `set_nodelay`, `try_clone` | works | `third_party/rust/std/src/net/tcp.rt:27-245,288`; tests `library/net/options.rt`, `ffi/closed_peer/src/main.rt`. DNS reads only `/etc/hosts` then `/etc/resolv.conf`, ignores `nsswitch.conf`, and puts IPv4 first (`library/std/README.md:121`). A socket raises no SIGPIPE (`ffi/closed_peer`). |
| `Instant::now`, `elapsed`, `duration_since`, `saturating_duration_since`, `SystemTime::now`, `UNIX_EPOCH`, `Duration::{from_secs, from_millis, as_secs, as_millis (u128), as_secs_f64}`, `thread::sleep` | works | `std/src/time/instant.rt:35-57`; `std/src/time/system.rt:12-64`; `third_party/rust/core/src/time.rt:78-157`; test `library/time/clocks.rt`. `now`/`sleep` panic if Linux refuses the call (`library/std/README.md:119`). |
| `HashMap`, `HashSet`, `BTreeMap`, `BTreeSet`, `VecDeque`, `BinaryHeap` | works\* | dialect tests `loose/`, `key_ranges/`, `loose_library/`. The hash seed is fixed, so keys an adversary picks can make it quadratic (use `RandomState`). Iteration order differs from rustc's (`dialect/README.md:77`; `library/std/README.md:168`). |
| `thread::spawn`, `join().unwrap()`, `Arc`, `Mutex::lock().unwrap()`, `mpsc`, `thread::scope` | works | The dialect has its own `Mutex`/`spawn`/`scope` whose `Result`s are always `Ok` (`library/std/README.md:145`); `mpsc` exists only in the dialect (`:146`). Test: `dialect/kept_handles/`. Panics abort the *process*, so a panicking thread kills everything. |
| `std::ffi::{CString, CStr, c_char, c_int, c_void, ..}`, `OsString::into_encoded_bytes` | works | `std/src/ffi.rt`; `core/src/ffi.rt:10-25` (`c_char = i8`); `third_party/rust/std/src/ffi/c_string.rt:105-306`; `.../os_string.rt:190,206` |
| `std::os::fd::{AsRawFd, IntoRawFd, FromRawFd, OwnedFd, RawFd=i32}`, `std::os::unix::io` (same module) | works | `third_party/rust/std/src/os/fd.rt:16-29`; `std/src/os/unix.rt` (`pub use crate::os::fd as io`) |
| `std::os::linux::*` raw syscalls | works\* | Rattle only (`std/src/os/linux.rt`). **Never use them in Ri**: rustc does not have them. |

---

## 3. Known miscompiles and traps, each with a coding rule

### 3.1 Method lookup picks another method (silent)

Source: `rattle/tests/dialect/README.md:93-140`; `rattle/docs/THREAT_MODEL_DETAILS.md:287-345`.

"A call takes the first method that fits, by Rattle's types and Rattle's library ... nothing warns of it yet" (`:95`).

- **The library's extra methods come before your trait's.** Examples are `try_push` on `Vec` and `close` on `File` (`:97`). A library trait's method (`call`, `is`, `downcast_*`, `error_outline`) can make yours ambiguous.
  - **Rule:** give methods of your own traits distinctive names (`json_get`, not `get`; `emit`, not `write`). When a name could collide, call it as `Trait::method(&x)`.
- **Where the library lacks a usual impl, lookup skips the impl that needs it.** `String` is not `Deref` or `Index<RangeFull>` (`:100`).
  - **Rule:** write `s.as_str()`, `v.as_slice()` and `&*x` explicitly. Do not rely on auto-deref chains through your own `Deref` impls.
- **`clone`/`to_owned` copy a *reference* to a library type that lacks `Clone`** (`:103`).
  - **Rule:** clone owned values, not `&T`. Check that each type you clone derives or implements `Clone`.
- **Globs bring in unchecked functions.** `use std::vec::*`, `std::io::*`, `std::os::linux::*`, `core::slice::*`, `std::alloc::*` contain unchecked functions (`at`, `extend_from_own`) that *hide yours*, "so an unproved build can read out of bounds". With `SliceIndex` in scope, its `index` "checks no bound" (`:140`; `THREAT_MODEL_DETAILS.md:352-354`).
  - **Rule:** no `use std::...::*` globs anywhere, and never import `SliceIndex`.
- **`std::io` and `std::fs` both have `read` and `write`, so those names are ambiguous under globs of both** (`:139`). The no-globs rule covers this.
- **Untyped operands and closure parameters.** An operand whose type only later code shows gets the other operand's type (`:129`); `-`/`!` operands get no expected type (`:132`); an untyped closure parameter that is text or a slice is refused (`:218`).
  - **Rule:** annotate closure parameters that are `&str`/`&[u8]` (`|w: &str| ..`), and give literals a suffix in generic or trait calls (`1u64`).
- **Generic calls inside comparison operands can run at another type** (`:131`).
  - **Rule:** do not put generic calls inside `<`/`==` operands. Bind them with a typed `let` first.
- **`<&str>::cmp` as a function value is refused** (`:206`), and so is `str::eq` as a pointer (`:205`).
  - **Rule:** `sort_by(|a, b| a.cmp(b))`; always pass closures, not method paths.
- **`Pin`-related lookups.** **Rule:** no hand-written futures or `Pin`.

### 3.2 Generic depth and run-time layout

Sources: `rattle/docs/REFERENCE.md:442-448` and the "Other rules" list of `rattle/docs/REFERENCE.md`.

- **Depth limit.** Types may nest at most 128 levels by value, and each impl behind a bound counts as a level. A recursion that adds three impls per call aborts after about 85 calls.
  - **Rule:** no polymorphic recursion. A recursive JSON parser must call itself at one fixed type, e.g. `fn parse_value(&mut self) -> Result<Json, E>` on a concrete `Parser<'a>`, never `fn f<I: Iterator>(it: Peekable<I>)` that recurses with a wrapped iterator.
- **Nested `impl Trait` returns.** "A returned `impl Trait` holds the impls that its function was given ... About 12 that take an iterator may nest, or 9 that take a closure."
  - **Rule:** do not return `impl Iterator` through more than 2–3 layers. `collect()` into a `Vec` at module boundaries.
- **Tables.** Generic code builds tables in a 256 MiB reserved area; a low `ulimit -v` kills the process with SIGSEGV (`:446`).
  - **Rule:** do not run Ri under a tight `ulimit -v`. Prefer concrete types in hot paths.

### 3.3 Aborts, output loss and missing destructors

Sources: `rattle/docs/REFERENCE.md:436-440`; `rattle/library/std/README.md:106,129`.

- A panic, a bad index or an overflow runs **no** `Drop`: no `BufWriter` flush and no temp-file cleanup. A stack overflow is a silent `SIGTRAP`.
  - **Rules:** flush stdout and log files explicitly after each logical unit of output. Bound recursion depth in the JSON parser (e.g. 512). Never rely on `Drop` for correctness-critical cleanup such as killing a child or deleting a lock file. Check bounds yourself before indexing input data, and return `Err` instead of panicking.
- `process::exit` flushes stdout; an abort does not (`library/std/README.md:106`).
  - **Rule:** exit through `std::process::exit` or by returning from `main`.
- A `thread_local!` value on the main thread is never dropped, so a `BufWriter` in one is never flushed (`:129`).
  - **Rule:** no `BufWriter` in thread-locals.

### 3.4 Other refusals a Rust programmer will hit

Each line comes from `rattle/tests/dialect/README.md:160-264` unless marked.

- `[value; 0]` unless `value` is `Copy` or a constant (`:258`).
- A tuple of 13 or more fields gets `Default`/`Debug`/`Hash`, which confuses lookup (`:104`).
  - **Rule:** no tuples longer than 4; use structs.
- `impl Trait for str` / `for [T]` meets no bound (`:91`). A trait impl for `dyn A`, and `PartialEq<str>`-style impls, are refused (`:231`).
  - **Rule:** implement traits for `&str`, `String`, `Vec<u8>` or your own newtype.
- `?Sized` generics (`:89`).
  - **Rule:** avoid `T: ?Sized`; take `&str` / `&[u8]` concretely.
- `extern` with no ABI, and `|a||b|` without a space (`:223`). An operator after a block that starts a statement, e.g. `{ .. } + 1` (`:229`).
- A cast between raw pointers that leaves a target unknown (`p as *const _`, `ptr::null_mut() as *mut u8`) (`:184`).
  - **Rule:** always write the full raw-pointer type.
- A cast of a function to a number or pointer (`:185`).
- `mem::discriminant` of a type parameter (`:167`).
- Overrides of `clone_from` (`:173`) or `fold` (`:237`).
- A const that depends on a generic parameter (`:239`). Write a `fn`.
- `r#` before a non-keyword (`:191`).
- `let it = format_args!(..)` used later (`:168`).
- `std::io::Error` holds only text (`library/std/README.md:108`).
  - **Rule:** keep structured error data in your own enum. Convert to `io::Error` only at the edge.
- Panic messages show a location only in an unconfined crate, and binaries have no line tables (`rattle/docs/REFERENCE.md:525`).
  - **Rule:** put context strings into every error you return.
- `HashMap` iteration order (`library/std/README.md:168`).
  - **Rule:** never let output order depend on `HashMap`/`HashSet` iteration. Sort, or use `BTreeMap`.
- `env!` reads only `--env` (`rattle/tests/dialect/README.md:25`).
  - **Rule:** no `env!("CARGO_..")`. Hard-code the version in a `const`, or read `env!("RI_VERSION")` and supply it as `--env ri/RI_VERSION=..` under Rattle and through `.cargo/config.toml` `[env]` under Cargo.
- Crate names: `alloc`, `os`, `access`, `heap`, `global` are taken by std's internal crates (`library/std/README.md:5`), as are `core` and `std`. A crate is identified by name only (`rattle/bazel/rules.bzl:17-19`).
  - **Rule:** prefix every Ri crate `ri_`.
- Exporting a `#[no_mangle]` function named like a libc function (`close`, `read`) silently replaces libc's (`rattle/compiler/backend/abi/ffi/README.md:44`).
  - **Rule:** never export C symbols.

### 3.5 Unproved-build memory-safety holes

These are in safe code (`rattle/docs/THREAT_MODEL_DETAILS.md:350-375`). They involve exotic lifetimes on closures or `impl Trait` in associated types, named impls, `const` blocks naming closures, and pinning.

- **Rule:** keep Ri's type-level code boring. No higher-ranked closures stored in structs with associated types, no `const { }` blocks, no `Pin`, no `unsafe` beyond the FFI module.

---

## 4. FFI recipe for child processes (compiles on rustc/Linux and on Rattle)

### 4.1 What Rattle allows across `extern "C"`

Sources: `rattle/compiler/backend/abi/ffi/README.md:1-46`; `rattle/compiler/backend/abi/ffi/foreign/src/c.rt:59-69,200-235`; `rattle/tests/errors/foreign/{blocks,signatures}.rt`.

- **Block form.** The block must be `unsafe extern "C" { .. }`. Rust 2024 requires the same, so this is common syntax.
- **`safe fn`.** Items may be marked `safe fn` inside the block, which rustc ≥1.82 also accepts.
- **Parameter names** must be plain identifiers or `_`. `mut x` is refused.
- **No generics** (lifetimes only) and **no `static`s** ("not supported yet: statics in `extern` blocks"). So `environ` and `errno` cannot be declared.
- **Allowed parameter and return types:**
  - integers, `bool`, `char`;
  - **any raw pointer**. `Head::Pointer` counts as a scalar and its pointee is not inspected, so `*const *const c_char` and `*mut SpawnAttr` are fine;
  - `&`/`&mut`, `NonNull`, `extern "C" fn`, and `Option` of those three;
  - `#[repr(C)]` structs (no `align`) and integer-`repr` enums, whose fields are any of these, arrays or slices.
- **Refused:** `&str`, arrays by value, tuples, non-`repr(C)` structs by value, `fn()` pointers, and `Option<*const u8>` (`tests/errors/foreign/signatures.rt`).
- **Slice trap.** A `&[u8]`/`&mut [u8]` *parameter* becomes **two** C arguments (pointer, length) (`ffi/README.md:27`; example `tests/ffi/values/src/main.rt:44` maps `&mut [u8]` onto `snprintf`'s `(buf, size)`).
  - rustc does *not* promise that: it warns (`improper_ctypes`) and passes a fat pointer.
  - **Rule:** never put a slice in an extern signature. Pass `ptr: *const u8, len: usize` explicitly.
- **Variadic functions** (`fcntl`, `open`, `printf`): declare once per argument list, with `#[link_name = ".."]` and the C-promoted types (`ffi/README.md:27`). rustc accepts the same non-variadic declaration, which is fine on x86-64 SysV for integer-only argument lists, but **avoid variadics in Ri**.
- **C type aliases:** `std::ffi::{c_char, c_int, c_void, ..}` exist. Rattle's `c_char = i8` (`library/core/src/ffi.rt:10`); on aarch64-linux rustc it is `u8`.
  - **Rule:** always write `c_char` (never `i8` or `u8`) for C strings, and get pointers from `CStr::as_ptr()`.
  - `CString::new`, `as_c_str`, `as_ptr`, `as_bytes_with_nul` exist (`library/third_party/rust/std/src/ffi/c_string.rt:105-226`). Use `cstring.as_c_str().as_ptr()`: Rattle's `as_ptr` is on `RefCStr`, while rustc reaches it through `Deref`, and this spelling works in both.
- **`fork`/`exec`.** After a raw `fork`, the child must not return to Rattle code. The child inherits the runtime's *ignored* `SIGPIPE` and any signals that `Signals::new` blocked, even across `exec`, "so reset those in the child". An import cannot return twice (`setjmp`, `vfork`) (`ffi/README.md:46`).
  - `posix_spawnp` avoids every one of these issues: it returns once, runs only libc code in the child, and can reset signals with `POSIX_SPAWN_SETSIGDEF` and `POSIX_SPAWN_SETSIGMASK`.
  - rustc's runtime also ignores SIGPIPE, so the same reset is needed there.
- **Native wrappers.** `std::os::linux::pipe2`/`poll`/`dup` exist (`library/std/src/os/linux.rt:368,1913,5499`), but they are Rattle-only. `fork`, `vfork`, `execve`, `wait4`, `waitid`, `kill` and `setpgid` are deliberately not in the logic (`rattle/logic/linux/calls/src/Calls.antt:531-560`).
  - **Portable choice:** `std::io::pipe()` for the pipe (exists in both), libc for everything else.
- **`environ`:** extern statics are refused. Rattle's program "gets a copy of the arguments and the environment that libc passes to `main`" (`ffi/README.md:91`).
  - **Rule:** rebuild envp from `std::env::vars_os()` with `OsString::into_encoded_bytes()`, which exists in both.
- **`errno`:** declare `fn __errno_location() -> *mut c_int` (glibc and musl both export it) and wrap the value with `io::Error::from_raw_os_error`.
- **Stack:** foreign code can count on `--foreign-stack` bytes, 100 KiB by default (`ffi/README.md:89`). glibc's `posix_spawn` maps its own child stack, so the default should be enough (unconfirmed by test).
- **Process lifetime:** libc starts the process and each Rattle thread is a pthread. The program ends through libc's `exit` (`ffi/README.md:87`).
- **Opaque libc structs** are passed by pointer. Allocate them as `#[repr(C)]` wrappers that are larger than any libc's version:
  - glibc and musl `posix_spawnattr_t` = 336 B;
  - `posix_spawn_file_actions_t` = 80 B;
  - `sigset_t` = 128 B.

  These sizes come from the libc headers, not from the Rattle repo, so verify them on your CI image with a 5-line C `sizeof` check.

### 4.2 Module `ri_os/src/spawn.rs` (sketch)

```rust
// ri_os/src/spawn.rs — Linux only. Same source for rustc (edition 2024, >= 1.87) and Rattle.
use std::ffi::{c_char, c_int, CString};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

#[repr(C)] struct SpawnAttr { opaque: [u64; 64] }   // >= 336 bytes, 8-aligned
#[repr(C)] struct FileActions { opaque: [u64; 32] } // >= 80 bytes
#[repr(C)] struct SigSet { bits: [u64; 16] }        // 128 bytes
#[repr(C)] struct PollFd { fd: c_int, events: i16, revents: i16 }

const POSIX_SPAWN_SETPGROUP: i16 = 0x02;
const POSIX_SPAWN_SETSIGDEF: i16 = 0x04;
const POSIX_SPAWN_SETSIGMASK: i16 = 0x08;
const SIGKILL: c_int = 9;
const SIGPIPE: c_int = 13;
const O_RDONLY: c_int = 0;
const POLLIN: i16 = 0x001;
const EINTR: c_int = 4;
const OUTPUT_CAP: usize = 4 << 20;

unsafe extern "C" {
    fn posix_spawn_file_actions_init(actions: *mut FileActions) -> c_int;
    fn posix_spawn_file_actions_destroy(actions: *mut FileActions) -> c_int;
    fn posix_spawn_file_actions_adddup2(actions: *mut FileActions, fd: c_int, new_fd: c_int) -> c_int;
    fn posix_spawn_file_actions_addopen(
        actions: *mut FileActions, fd: c_int, path: *const c_char, flags: c_int, mode: u32,
    ) -> c_int;
    fn posix_spawnattr_init(attr: *mut SpawnAttr) -> c_int;
    fn posix_spawnattr_destroy(attr: *mut SpawnAttr) -> c_int;
    fn posix_spawnattr_setflags(attr: *mut SpawnAttr, flags: i16) -> c_int;
    fn posix_spawnattr_setpgroup(attr: *mut SpawnAttr, group: c_int) -> c_int;
    fn posix_spawnattr_setsigdefault(attr: *mut SpawnAttr, set: *const SigSet) -> c_int;
    fn posix_spawnattr_setsigmask(attr: *mut SpawnAttr, set: *const SigSet) -> c_int;
    fn sigemptyset(set: *mut SigSet) -> c_int;
    fn sigaddset(set: *mut SigSet, signal: c_int) -> c_int;
    fn posix_spawnp(
        pid: *mut c_int, file: *const c_char, actions: *const FileActions,
        attr: *const SpawnAttr, argv: *const *const c_char, envp: *const *const c_char,
    ) -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn kill(pid: c_int, signal: c_int) -> c_int;
    fn poll(fds: *mut PollFd, count: u64, timeout_ms: c_int) -> c_int;
    fn __errno_location() -> *mut c_int;
}

fn last_errno() -> c_int {
    unsafe { *__errno_location() }
}

/// posix_spawn* return an error number instead of setting errno.
fn check(code: c_int) -> io::Result<()> {
    if code == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(code)) }
}

fn c_string(bytes: Vec<u8>) -> io::Result<CString> {
    CString::new(bytes).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "NUL byte in argument"))
}

/// argv or envp: pointers into `owned`, then a null. `owned` must outlive the result.
fn pointer_list(owned: &[CString]) -> Vec<*const c_char> {
    let mut list: Vec<*const c_char> = Vec::with_capacity(owned.len() + 1);
    for item in owned {
        list.push(item.as_c_str().as_ptr());
    }
    list.push(std::ptr::null::<c_char>());
    list
}

fn environment() -> io::Result<Vec<CString>> {
    let mut out = Vec::new();
    for (key, value) in std::env::vars_os() {
        let mut entry: Vec<u8> = key.into_encoded_bytes();
        entry.push(b'=');
        entry.extend_from_slice(value.into_encoded_bytes().as_slice());
        out.push(c_string(entry)?);
    }
    Ok(out)
}

/// Turns a waitpid status into a shell-style exit code.
fn exit_code(status: c_int) -> i32 {
    let signal = status & 0x7f;
    if signal == 0 { (status >> 8) & 0xff } else { 128 + signal }
}

fn wait_for(pid: c_int) -> io::Result<i32> {
    let mut status: c_int = 0;
    loop {
        let result = unsafe { waitpid(pid, &mut status as *mut c_int, 0) };
        if result == pid {
            return Ok(exit_code(status));
        }
        let errno = last_errno();
        if errno != EINTR {
            return Err(io::Error::from_raw_os_error(errno));
        }
    }
}

/// Waits up to `ms` for `fd` to be readable. Returns false on timeout.
fn readable(fd: c_int, ms: c_int) -> io::Result<bool> {
    let mut entry = PollFd { fd, events: POLLIN, revents: 0 };
    loop {
        let ready = unsafe { poll(&mut entry as *mut PollFd, 1, ms) };
        if ready >= 0 {
            return Ok(ready > 0);
        }
        let errno = last_errno();
        if errno != EINTR {
            return Err(io::Error::from_raw_os_error(errno));
        }
    }
}

/// Runs `/bin/sh -c cmd`. Stdout and stderr share one pipe; stdin is /dev/null.
/// Returns (exit code, combined output). The process group is killed on timeout (code 124).
pub fn run_command(cmd: &str, timeout: Duration) -> io::Result<(i32, Vec<u8>)> {
    let (mut reader, writer) = std::io::pipe()?; // both ends are O_CLOEXEC
    let write_fd: c_int = writer.as_raw_fd();

    let shell = c_string(b"/bin/sh".to_vec())?;
    let args: Vec<CString> = vec![shell.clone(), c_string(b"-c".to_vec())?, c_string(cmd.as_bytes().to_vec())?];
    let argv = pointer_list(args.as_slice());
    let env = environment()?;
    let envp = pointer_list(env.as_slice());
    let dev_null = c_string(b"/dev/null".to_vec())?;

    let mut actions = FileActions { opaque: [0; 32] };
    let mut attr = SpawnAttr { opaque: [0; 64] };
    let mut defaults = SigSet { bits: [0; 16] };
    let mut empty = SigSet { bits: [0; 16] };
    let mut pid: c_int = 0;
    let spawned = unsafe {
        let a = &mut actions as *mut FileActions;
        let s = &mut attr as *mut SpawnAttr;
        check(posix_spawn_file_actions_init(a))?;
        check(posix_spawnattr_init(s))?;
        let result = (|| -> io::Result<()> {
            check(posix_spawn_file_actions_addopen(a, 0, dev_null.as_c_str().as_ptr(), O_RDONLY, 0))?;
            check(posix_spawn_file_actions_adddup2(a, write_fd, 1))?; // dup2 clears CLOEXEC
            check(posix_spawn_file_actions_adddup2(a, write_fd, 2))?;
            sigemptyset(&mut empty as *mut SigSet);
            sigemptyset(&mut defaults as *mut SigSet);
            sigaddset(&mut defaults as *mut SigSet, SIGPIPE); // undo the runtime's SIG_IGN
            check(posix_spawnattr_setsigdefault(s, &defaults as *const SigSet))?;
            check(posix_spawnattr_setsigmask(s, &empty as *const SigSet))?;
            check(posix_spawnattr_setpgroup(s, 0))?; // own process group = child's pid
            check(posix_spawnattr_setflags(
                s, POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK,
            ))?;
            check(posix_spawnp(
                &mut pid as *mut c_int, shell.as_c_str().as_ptr(),
                a as *const FileActions, s as *const SpawnAttr,
                argv.as_slice().as_ptr(), envp.as_slice().as_ptr(),
            ))
        })();
        posix_spawn_file_actions_destroy(a);
        posix_spawnattr_destroy(s);
        result
    };
    drop(writer); // the parent's copy, so EOF arrives once the child exits
    spawned?;

    let deadline = Instant::now() + timeout;
    let mut output: Vec<u8> = Vec::new();
    let mut buffer = [0u8; 8192];
    let mut timed_out = false;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let ms = left.as_millis().min(60_000) as c_int;
        if left.is_zero() || !readable(reader.as_raw_fd(), ms)? {
            if Instant::now() >= deadline {
                timed_out = true;
                unsafe { kill(-pid, SIGKILL) };
                break;
            }
            continue;
        }
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        let room = OUTPUT_CAP.saturating_sub(output.len());
        output.extend_from_slice(&buffer[..count.min(room)]);
    }
    let code = wait_for(pid)?;
    Ok((if timed_out { 124 } else { code }, output))
}
```

Notes on the sketch:

- **Status: not compiled under either toolchain.**
  - Under Rattle the riskiest spots are the immediately called closure inside `unsafe` and `Vec<*const c_char>`. If either is refused, turn the closure into a plain `fn` that takes the two raw pointers.
  - In rustc, check `extern` signatures against the `libc` crate's definitions once (as a dev-only test), even though Ri itself does not depend on `libc`.
- **Reads.** `reader.read` uses std's `Read` for `PipeReader`, which exists in both (`library/std/src/io/pipe.rt:52`). So only spawn, wait, kill and poll go through libc.
- **Descriptors.** Never call libc `close` on a descriptor that a std object still owns (double close). Let `drop` close it.
- **Group kill.** `kill(-pid, ..)` reaches grandchildren because of `setpgroup(0)`. Keep a `pid` registry for the Ctrl-C path.

### 4.3 Linking

- **cargo:** glibc is linked by default on `*-linux-gnu`, so no `#[link]` is needed. Rattle refuses `#[link]` (`rattle/docs/REFERENCE.md:520`).
- **Rattle:** `cc_deps = []` (Bazel) or the image steps in §5.3. In both, libc supplies the symbols (`ffi/README.md:75`).

---

## 5. Build recipe without Bazel

### 5.1 Toolchain bundle (produce once, on the bootstrap machine)

1. **Bootstrap.** `./bootstrap.sh` gives `rattle/build/rattle` (see notes §1). It is statically linked and links musl (`rattle/README.md:73`), so it should run on any x86-64 Linux with AVX2. That portability claim is unconfirmed.
2. **Library artifacts** (needs Bazel once):
   `cd rattle && bazel build --output_groups=code //library/{core,os,access,heap,global,alloc,std}` (`rattle/README.md:45`).
   The `code` group (`rattle/bazel/rules.bzl:109-128,218-222`) puts these in `bazel-bin/library/<c>/` for each crate `<c>` in `core os access heap global alloc std`:
   - `<c>.rti`: interface; dependents are checked against it;
   - `<c>.rtc`: codegen interface (layouts, inline functions);
   - `<c>.rtb`: bodies (read at `-O3`);
   - `<c>.rtg`: exports (generic/inline bodies, read by dev builds);
   - `<c>.rto`: O3 object;
   - `<c>.baseline.rto`;
   - `<c>.rts`: a **symlink** to `<c>.rto`, the object that `rattle build` links (`rules.bzl:119-126`). Copy with `cp -L`.
3. **Bundle tarball:** `rattle`, `library/<c>/<c>.{rti,rtc,rtb,rtg,rto,rts,baseline.rto}` for the 7 crates, plus `LICENSE`/`NOTICE` and the `third_party` licences (notes §9).
   - The bundle is tied to that exact `rattle` binary, since interfaces are not a stable format (unconfirmed, but assume it).
   - All steps of one program must use the same `--max-type-depth` (`rattle/compiler/cli/src/arguments.rt:101-107`). Keep the default.
4. **CI job needs:** the bundle, `gcc` (or `cc`) and glibc dev files for FFI images, and an AVX2 x86-64 host to *run* the result (notes §1). Bazel is not needed.

### 5.2 Pure crates and tools without FFI: `rattle build`

Multi-crate form, from `rattle/README.md:46-49` and USAGE (`rattle/compiler/cli/src/arguments.rt:11-15`): `build NAME=ROOT[,DEPENDENCY]...`, one argument per crate, dependencies by name. A crate that is already built is named by its `.rti`, which must sit beside its other files.

```sh
R=/opt/rattle/rattle; L=/opt/rattle/library; LIBS="core os access heap global alloc std"
$R build --unproved -O3 --threads "$(nproc)" --crate-name ri_jsontool --output out/ri_jsontool \
  --library-crates core,os,access,heap,global,alloc,std \
  $(for c in $LIBS; do echo "$c=$L/$c/$c.rti"; done) \
  ri_json=crates/ri_json/src/lib.rs,core,std \
  ri_jsontool=crates/ri_jsontool/src/main.rs,ri_json,core,std
```

- **Dependencies:** the README example lists `core,std` as dependencies; do the same.
- **Optimisation:**
  - The default is a dev build (specialises, inlines small functions, uses `--fuel`, default 1024).
  - `-O3` runs every pass. `--whole-program` (with `-O3`) optimises all crates as one.
  - `--profile FILE` (with `-O3`) uses a measured profile. How to produce one without Bazel is unconfirmed; `profile.txt` beside the compiler's own BUILD (`rattle/compiler/cli/rattle/profile.txt`) is an example of one.
  - `--processor` is accepted only by `theorem` and `verdict`, and an unproved build ignores it (`arguments.rt:90-99,140-143,441-448`; `rattle/bazel/proofs.bzl:299`).
- **Other `build` flags:**
  - `--incremental`/`--watch` rebuild in place (`arguments.rt:38-40`).
  - `--feature CRATE/NAME`, `--edition CRATE/YEAR`, `--env CRATE/NAME=VALUE`, `--no-debug-assertions CRATE`. Each must name a crate of this build (`arguments.rt:398-421`).
  - `build` refuses `--tests` and every proof option (`arguments.rt:373-395`).
- **Limitation:** `rattle build` refuses any program that needs an image, i.e. calls foreign code (`rattle/compiler/cli/rattle/src/build/executable.rt:60,84`; `rattle/compiler/cli/src/steps.rt:229-234`). So the `ri` binary itself needs §5.3.

### 5.3 The `ri` binary with libc FFI: step pipeline

This is what `rattle_library`/`rattle_binary` run (`rattle/bazel/rules.bzl:52-94,109-150,268-275`; `rattle/bazel/foreign.bzl:63-77`; `rattle/compiler/backend/abi/ffi/README.md:79-85`). The command lines are derived from those rules and have not been run, so treat them as unconfirmed.

For each own crate `C` in dependency order:

- `DEPS_I` = `--interface X.rti` for each *direct* dependency (std included).
- `DEPS_C` = `--codegen-interface X.rtc` for each direct dependency.

```sh
# 1. interface (+ codegen interface)
$R interface --crate-name C --output C.rti --codegen-output C.rtc $DEPS_I $DEPS_C crates/C/src/lib.rs
# 2. bodies (+ exports)
$R bodies --crate-name C --output C.rtb --export-output C.rtg $DEPS_I $DEPS_C crates/C/src/lib.rs
# 3a. dev object: its bodies + the .rtg of EVERY crate below it (transitively, std's 7 included)
$R object --crate-name C --output C.rts --threads "$(nproc)" C.rtb $ALL_RTG_BELOW
# 3b. or O3 object: its bodies + the .rtb of every crate below
$R object --crate-name C --output C.rts --threads "$(nproc)" -O3 C.rtb $ALL_RTB_BELOW
```

Then, with `OBJECTS` = the `.rts` of every crate in post-order (`core os access heap global alloc std ri_json ri_sse ri_http ri_os ri`):

```sh
$R imports --crate-name ri --output imports.o $OBJECTS     # ELF object naming the foreign functions; it has main
cc imports.o -o image                                       # glibc, dynamic by default; add C helpers or -static here
$R link --unproved --crate-name ri --output ri --image image $OBJECTS
```

- **Whole program:** `rattle object -O3 --whole-program` takes every crate's bodies and gives one object, which is then the only object to link (`arguments.rt:96`; `rules.bzl:145,226-230`).
- **Libc:** Bazel links the image with rustc as a `#![no_main]` binary (`foreign.bzl:47-77`), i.e. Rust's std plus the default glibc target. glibc dynamic is therefore the tested path. "It may be static or dynamic, and position independent or not" (`ffi/README.md:77`). musl is untested (notes §5).
- **Runtime options:** `--stack-size`, `--table-space` and `--foreign-stack` go on `link` (`arguments.rt:85-86,136-138`).
- **Stripping:** strip `image`, never the joined `ri` (`ffi/README.md:85`).
- **`--library-crates`:** Bazel passes it only when compiling std's own crates (`rattle/bazel/proofs.bzl:70-99`), so own crates' steps do not need it.

### 5.4 Bazel alternative

```starlark
# MODULE.bazel: bazel_dep(name = "rattle") + local_path_override(...)   (see notes "Smallest hello world")
load("@rattle//bazel:rules.bzl", "rattle_binary", "rattle_library", "rattle_test")
rattle_library(name = "ri_json", root = "crates/ri_json/src/lib.rs", srcs = glob(["crates/ri_json/src/**"]),
               deps = ["@rattle//library/std"], proved = False)
rattle_library(name = "ri_os", root = "crates/ri_os/src/lib.rs", srcs = glob(["crates/ri_os/src/**"]),
               deps = ["@rattle//library/std"], cc_deps = [], proved = False)
rattle_binary(name = "ri", root = "crates/ri/src/main.rs", srcs = glob(["crates/ri/src/**"]),
              deps = [":ri_json", ":ri_os", "@rattle//library/std"], cc_deps = [],
              proved = False, o3 = True, whole_program = True)
rattle_test(name = "ri_json_test", crate = ":ri_json", proved = False)
```

- **Root and `srcs`.** Without `root`, a rule globs `src/main.rs`/`src/main.rt` (or `lib`) in its package (`rules.bzl:374-381`). By default every rule in a package shares that package's `src/` (`rattle/docs/REFERENCE.md:28`), so one package per crate is simpler. Whether `root`/`srcs` accept these paths outside `src/` is unconfirmed.
- **`cc_deps`.** An empty list means libc only, and every binary above a crate with an `extern` block needs it too (`ffi/README.md:75`; `rules.bzl:237`). Foreign code forces `proved = False` or `axioms` (`rules.bzl:484`).

---

## 6. Testing under Rattle

- **No `rattle test`, and `build` refuses `--tests`** (`rattle/compiler/cli/src/arguments.rt:376`).
- **The Bazel path:**
  - Build the crate with `--tests` through the step pipeline, which keeps the tests (`rattle/tests/runner/README.md:49`).
  - Build a harness binary from `rattle/bazel/harness/plain.rt` + `protocol.rt`. Its `builtin # with_tests` expands to a `match` from test id to `::krate::name` (`rattle/compiler/syntax/expand/src/built_in.rt:131-150`).
  - `rattle test-list ROOT` writes ids and names (`arguments.rt:34`).
  - `rattle/bazel/run_tests.sh` runs `harness <hex id>` once per test, in its own process. Exit 50 = passed, 51 = returned an error, 52 = no such test, 132 = panicked (SIGILL), 133 = out of room (SIGTRAP) (`run_tests.sh:11-23`; `rattle/bazel/harness/protocol.rt:7-9`).
  - You could copy this by hand, but it is the least-documented corner, so it is unconfirmed.
- **Recommended pattern (works the same under cargo):**
  1. Put each test body in a normal, non-`cfg(test)` function in a `checks` module of the crate under test. Write it as `pub fn check_parse_nested() -> Result<(), String>`, returning `Err` instead of panicking where practical.
  2. **cargo:** a `#[cfg(test)] mod tests` with `#[test] fn parse_nested() { checks::check_parse_nested().unwrap() }`. A `macro_rules!` can generate these and the runner table from one list.
  3. **Rattle:** a binary crate `ri_selftest`:
     - `ri_selftest --list` prints the names;
     - `ri_selftest NAME` runs exactly one check through a `match name { "parse_nested" => checks::check_parse_nested(), .. }`, prints `ok`/the error, and exits 0/1.
     - Use a `match`, not a `const` table of `fn` pointers: function pointers have documented oddities in constants (`rattle/docs/THREAT_MODEL_DETAILS.md`, "Two pointers to one function").
  4. **Driver script** (each test in its own process, since a panic aborts the whole process):
     `for t in $(./ri_selftest --list); do timeout 60 ./ri_selftest "$t" || { echo "FAIL $t ($?)"; fail=1; }; done`.
     Status 132 means the test panicked.
  5. Integration tests that need child processes run `ri` itself against fixtures. With the Rattle `ri` binary, spawning works through §4.
- **Bazel alternative:** `rattle_test(name = "x_test", crate = ":x", proved = False)` runs the crate's `#[test]` functions (`rattle/tests/runner/stack/BUILD.bazel`; `rattle/bazel/rules.bzl:523-539`).
  - Tests that return `Result` are fine in the dialect (`rattle/tests/runner/README.md:5`).
  - A test in the crate root can't be called `main` (`:60`).

---

## 7. Ri coding rules (one page)

1. **Files:** only `.rs`, edition 2024, rustc ≥ 1.88 (let chains; `io::pipe` needs 1.87). Never write `#![dialect(..)]`, contracts, `#[total]`/`#[unconfined]`, `#![no_std]`.
2. **Dependencies:** none from crates.io (no `libc`, `serde`, `anyhow`, `thiserror`), no build scripts, no proc macros. Crate names start with `ri_`, and never `core`/`std`/`alloc`/`os`/`access`/`heap`/`global`.
3. **No `std::process::Command`**, `env::set_var` or `io::Error::last_os_error`. Use `ri_os::run_command` (posix_spawnp over FFI), an explicit env map, and `__errno_location`.
4. **All `unsafe` and `extern "C"` live in `ri_os`.** Declare with `unsafe extern "C"`; take raw pointers and `(ptr, len)`, never slices, `&str`, tuples, arrays by value or `Option<*const T>`; no variadics, extern statics or `#[link]`; use `c_char`/`c_int` aliases; write every raw-pointer cast with its full type.
5. **No `use ...::*` globs from std or core.** Especially not `std::vec`, `std::io`, `std::os::linux`, `core::slice`, and never import `SliceIndex`. Import items by name.
6. **Name your trait methods distinctively.** Call them as `Trait::method(&x)` wherever a std method of that name might exist. Do not rely on auto-deref through your own `Deref` impls.
7. **Write types where inference is subtle:** closure parameters that are `&str`/`&[u8]`, literals in generic or trait calls (`1u64`), and results of branches that mix `&String`/`&str`. Do not call generic functions inside comparison operands.
8. **Use explicit conversions:** `s.as_str()`, `v.as_slice()`, `&*boxed`. Not `&s[..]` on a `String`, not `let _ = v[n..]`.
9. **Keep generics shallow.** No polymorphic recursion, no `T: ?Sized`, no `impl Trait for str`/`[T]`/`dyn`, no `Pin`/async, no tuples over 4 fields. `collect()` iterator chains at function boundaries instead of returning nested `impl Iterator`.
10. **Recursion depth.** Recursive parsers run at one concrete type and carry an explicit depth limit (e.g. 512), because a stack overflow is a silent SIGTRAP.
11. **Assume any panic kills the process with no destructors.** Validate input and return `Err` instead of indexing blindly. Flush stdout, stderr and logs explicitly. Never depend on `Drop` to kill children or remove files. A thread panic kills all threads.
12. **Errors:** a crate-local `enum Error` with `From` impls and context strings. Treat `io::Error` as text-only, beyond `kind()` and `raw_os_error()`. Never match on OS error message text.
13. **Constants and statics:** literals only. No `static mut`; no statics that call library constructors (`Mutex::new`, `AtomicUsize::new`, `OnceLock`); no `thread_local!`. Pass state explicitly. No consts that depend on generic parameters, and no `[x; 0]`.
14. **No `include_bytes!`, no `env!("CARGO_*")`.** Use `include_str!` with a literal path, or `const VERSION: &str` (or pass `--env ri/RI_VERSION=..` under Rattle).
15. **Output:** never let it depend on `HashMap`/`HashSet` order; use `BTreeMap` or sort. Never compare the `{:?}` text of std types (floats, `Duration`, iterators, errors) in tests; format numbers yourself with `{}`/`{:.N}`.
16. **`cfg`:** `cfg(feature = "rattle")` is the only switch between toolchains (pass `--feature ri_x/rattle` to Rattle; leave it off in Cargo). Never use `target_env`/`target_abi` cfgs (they are empty under Rattle). Gate the Linux-only `ri_os` with `#[cfg(target_os = "linux")]` and a stub for other targets, so pure crates still build on Windows/ARM64.
17. **Networking:** plain `TcpStream` with `set_read_timeout`/`set_write_timeout`. Hostnames resolve only through `/etc/hosts` and `/etc/resolv.conf` under Rattle; give users an IP-literal override for proxies.
18. **Threads:** `std::thread::spawn` + `Arc<Mutex<_>>` + `mpsc` are fine. Keep `lock().unwrap()` (the dialect returns `Ok`), avoid lock-ordering cycles (no deadlock detection unproved), and never hold a lock across a child-process wait.
19. **Tests:** test bodies are plain `pub fn check_x() -> Result<(), String>` callable from both `#[test]` (cargo) and the `ri_selftest` runner binary (Rattle, one process per test, exit 132 = panic).
20. **CI order:**
    1. `cargo test` on any OS for pure crates and on Linux for `ri_os`;
    2. Rattle `build` of each pure crate plus `ri_selftest` (catches dialect refusals early);
    3. the step pipeline + `cc` image + `link` for `ri`;
    4. run the selftest loop and a smoke test of `run_command` (`echo hi; exit 3` → `(3, b"hi\n")`, and a `sleep` killed by the timeout → 124).
