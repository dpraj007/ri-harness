# Rattle capability notes (reference for the Ri port)

Derived by reading anthropics/rattle (Apache-2.0); all paths are relative to that repository's root.

Rattle can build a working binary with file I/O, but its standard library cannot start a child process and has no TLS, HTTP, JSON or crypto. All of those have to come through C (or Rust) code that you link in, and that code is outside what Rattle verifies.

## 1. Building the toolchain
- **Requirements** (`rattle/README.md:31,55`): x86-64 Linux with AVX2, rustup, network access, gcc, Bash 4.4 or later, coreutils 8.31 or later, Bazelisk installed as `bazel`, and the `x86-model/` folder next to `rattle/`.
- **Versions:** Bazel 9.3.1 (`rattle/.bazelversion`). Rust nightly-2026-08-15 (`antt/rust-toolchain.toml`; also in `rattle/MODULE.bazel`). rules_rust 0.74.0 and rules_cc 0.2.18.
- **Commands** (`rattle/README.md:57-60`): `(cd ../antt && rustup target add x86_64-unknown-linux-musl)`, then `./bootstrap.sh`. The result is `rattle/build/rattle`.
- **What bootstrap.sh does:** Cargo builds AnTT (the proof checker, built for musl and linked with rust-lld). AnTT then runs a small compiler written in AnTT, which compiles the real compiler. That compiler rebuilds itself four more times, and the last two O3 builds must match byte for byte (`rattle/bootstrap.sh:5-15`, `rattle/bootstrap/README.md`). AnTT is also linked into `rattle`, which checks every proof.
- **Cost signals:**
  - Bootstrap: 4–6 hours on 12 cores with 32 GiB RAM; about 10 GB of disk (`README.md:31,55`).
  - Rebuilding from an existing `rattle`: about 45 minutes (`:62`). A run "can be silent for an hour" (`:62`).
  - Each AnTT compile job uses up to 4 GiB (`rattle/bootstrap/steps.sh:132-141`).
  - The first build of any program re-checks the logic and library proofs: about 5 minutes on 12 cores (`README.md:38`).
  - The full test suite: about 90 + 45 minutes, 32 GiB, 100 GB (`:66`).
- **Prebuilt binaries, images, CI:**
  - There are no prebuilt binaries or container image in the repo.
  - The GitHub API shows 0 releases and no `.github` folder.
  - There is no CI config. The canonical commands are only the README ones: `bazel test --define checked=off //...` and `bazel test //compiler:proved //compiler:verdicts`.
  - `rattle/BUILD.bazel:4` says "Download build/rattle first, or run ./bootstrap.sh", but I found nothing to download.
- **CPU features:**
  - The model assumes an x86-64-v3 processor, i.e. AVX2 (`rattle/docs/THREAT_MODEL.md:33`).
  - AVX-512 is only used if you opt in with `processor = "x86-64-v4+..."` (`rattle/bazel/proofs.bzl:299`).
  - SHA-256 is done "in ordinary instructions, as x86-64-v3 has no others", so SHA-NI is not needed (`rattle/compiler/backend/codegen/baseline/src/vector/sha256.rt:4`).
  - From outside the repo, please verify: QEMU's emulator needs version 7.2 or later for AVX2. GitHub's standard Linux runners have 16 GB RAM and a 6-hour job limit, which is below the 32 GiB requirement and may not fit the bootstrap.

## 2. Building your own program
- **Layout** (`rattle/docs/GUIDE.md:7-28`): `src/main.rt` or `src/main.rs`, plus optional `specs/` and `proofs/`, plus a `BUILD.bazel` with `rattle_binary` or `rattle_library`. There is no manifest file; the crate name is the rule's name.
- **Separate repo:** supported. `rattle/tests/outside/` shows one, using `bazel_dep(name="rattle")` with `local_path_override` (`rattle/docs/REFERENCE.md:30`). The rattle checkout it points at must contain `build/rattle`, because `rattle/BUILD.bazel:5-12` copies it.
  - If you call C or Rust code, your own module has to register a Rust toolchain: rattle registers its own only as a dev dependency (`rattle/MODULE.bazel:52-57`).
- **Without Bazel for your own crate:** `rattle build --unproved` (`rattle/README.md:42-51`). It still needs the standard library's compiled interfaces, built once with `bazel build --output_groups=code //library/{core,os,access,heap,global,alloc,std}`.

## 3. Proofs: what you can skip
- **Skipping proofs entirely:** `proved = False` on the rule, or `rattle build --unproved`. Then nothing is guaranteed: "even safe code can corrupt memory" (`README.md:42`, `GUIDE.md:33`).
- **Plain Rattle (`.rt` files):** `+ - * / << as`, indexing `a[i]` and slicing `&a[i..j]` each create something you must prove. Nothing is checked at run time (`GUIDE.md:197-211`). So plain `.rt` built without proofs does no bounds or overflow checks at all.
- **Rust dialect (`.rs` files, or `#![dialect(Rust)]`):** overflow and bad indices panic at run time. The compiler proves memory safety by itself, with no contracts and no handwritten proofs (`GUIDE.md:35-48`; `rattle/tests/dialect/README.md:3,54-69`; the `rattle/tests/first_programs/*` examples).
- **Other markers:** `#[total]`, `#[never_panics]`, `#[unconfined]` (required for printing), `unproved = [modules]`, `axioms = [...]` (`GUIDE.md:86-97`, `REFERENCE.md:56-77`). There is no "admit" or `sorry`: a `?` hole fails the build.
- **Realistic cost for 3,000 lines of I/O and string code:** write it in the Rust dialect. With `proved = False` the proof effort is zero. A proved build may still hit unsupported cases that need a handwritten proof (`rattle/compiler/proving/proof-terms/README.md:104`), or a "compiler bug" proof failure, or AnTT's step limit (`REFERENCE.md:525-528`). Calling C code forces `proved = False` or axioms (below).

## 4. Standard library inventory
- **Present:**
  - `String`, `str`, `char` with Unicode 17 tables.
  - `Vec`, `VecDeque`, `HashMap`/`HashSet` (fixed seed), `BTreeMap`/`BTreeSet`, `BinaryHeap`, `LinkedList`, `Option`/`Result`.
  - `format!`, `print!`, `println!`, `eprintln!`, `write!`, `dbg!` (`rattle/library/third_party/rust/std/src/macros.rt`).
  - `str::parse` and `from_str_radix`.
  - File system: `fs::read_to_string`, `write`, `OpenOptions` (append/create), `create_dir_all`, `read_dir`, `metadata`, `remove_*` (`rattle/library/third_party/rust/std/src/fs/`).
  - stdin/stdout/stderr including `read_line`; `env::args`, `var`, `vars`.
  - `time` (`Instant`, `SystemTime`, `sleep`).
  - Threads, `Mutex`, `RwLock`, `Condvar`, atomics, `Arc`; `mpsc` only in the Rust dialect.
  - An allocator modelled on mimalloc (`rattle/library/heap`).
  - Networking: `TcpStream::connect` and `connect_timeout`, timeouts, UDP, Unix sockets (`.../net/tcp.rt:27-160`), and DNS via `/etc/hosts` and `resolv.conf` (`rattle/library/std/README.md:121`).
- **Partial:**
  - Environment: nothing can set a variable (`std/README.md:117`).
  - Panics abort with `SIGILL`; no unwinding (`GUIDE.md:234-236`).
  - Rarer methods on many types are missing.
- **Absent:**
  - Process spawning: "There is no `Command`, since the logic doesn't allow its calls" (`std/README.md:122`, `GUIDE.md:278`).
  - `mmap`.

## 5. System calls, FFI and assembly
- **Raw system calls:** `std::os::linux` has about 300 thin wrappers (`rattle/library/std/src/os/linux.rt`, 6,629 lines), declared as `#[system_call = "name"] unsafe fn ...` (`linux.rt:46`). The name resolver accepts that attribute in your own crate (only `report` is limited to core: `rattle/compiler/resolve/src/headers/function.rt:555-575`).
  - The backend's fixed table (`rattle/compiler/backend/runtime/src/calls.rt:7`) does not include fork, vfork, execve, execveat, wait4, waitid, kill, mmap, clone or clone3. The logic excludes them on purpose (`rattle/logic/linux/calls/src/Calls.antt:531-560`: "A program starts no child").
  - I did not confirm the exact error you get when declaring one of these. In practice, treat them as unavailable.
  - `pipe`, `pipe2`, `dup2`, `poll` and `epoll` are present.
- **FFI to C:** `unsafe extern "C" { ... }` with `cc_deps = [...]`; an empty list means libc only. Callbacks are `extern "C" fn` (`rattle/compiler/backend/abi/ffi/README.md:1-46`). A static or dynamic executable "image" is linked by the system toolchain through rules_rust, and then the Rattle program is added to it. "libc starts the process" in this case, so the "no glibc" rule applies only to programs without foreign code (`:73-91`).
  - Manual route without Bazel: `rattle imports`, then `cc imports.o ... -o image`, then `rattle link --unproved --image image` (`:79-83`).
  - Restrictions: variadic functions must be declared once per argument list (relevant to curl's `setopt`). `#[link]` and statics in extern blocks are refused (`REFERENCE.md:520`).
  - The README explicitly covers `fork` followed by `exec` in the child: don't return to Rattle code after the fork, and reset `SIGPIPE` (`ffi/README.md:46`).
  - A static C library such as mbedTLS or BearSSL would plausibly link through `cc_deps` or the image. No such example exists in the repo, and nothing tests musl-built objects.
  - Rust crates can be called through `extern "Rust"` with `rust_deps` (`:48-71`). Pulling crates from crates.io is not shown anywhere.
- **Verification impact:** a program that C code calls back into needs `proved = False` (`GUIDE.md:280`). Otherwise each C function's contract is taken as an axiom (`rattle/bazel/rules.bzl:484`).
- **Inline assembly:** no `asm!`. An `asm fn` can only compute on its arguments, and a proof refuses one that makes a system call (`rattle/logic/assembly/README.md:3,65`).

## 6. Missing pieces for the harness
- **TLS, HTTP, crypto, JSON:** none of them in the library, examples or tests. JSON appears only as a trace writer in `rattle/tools/tracer/src/report/json.rt`. SHA-256 exists only as an internal compiler operation, with nothing in the library to call it.
- **fork, execve, pipe:** pipe yes; fork, exec and wait only through the C library over FFI.
- **Fallback with `curl`:** feasible only through FFI (`posix_spawnp`, `waitpid`, plus the native `pipe2`). Also through FFI, you could link libcurl directly.

## 7. Differences from Rust that will bite
- Types are linear by default: you need `#[derive(Drop)]` and `T: Drop` bounds. The Rust dialect makes these implicit.
- `str`, `[T]` and `dyn` are not types.
- Generics are not monomorphised: type layout is done at run time, with a depth limit of 128, and can abort at run time.
- There is no unwinding.
- `lock()` and `join()` return no `Result`.
- Closures carry contracts.
- Missing: `static mut`, `union`, `asm!`, `include_bytes!`, procedural macros, build scripts, a package manager (`GUIDE.md:211-283`, `REFERENCE.md:520`).
- `macro_rules!` works.
- Method lookup can silently pick a different method from the one you expect, which is a known front-end miscompile (`rattle/tests/dialect/README.md:93-140`, `THREAT_MODEL.md:63`).
- Binaries have no line-number debug information.

## 8. Testing
- Write `#[test]` functions, use the `rattle_test(name, crate=...)` rule, and run `bazel test //:x_test`. Each test runs in its own process. Tests are proved unless the crate is `proved = False`.
- References: `rattle/tests/runner/README.md`, `rattle/tests/runner/stack/BUILD.bazel`.
- There is no `rattle test` command.

## 9. License
- Apache-2.0 (`LICENSE`, `rattle/LICENSE`, `NOTICE`).
- Code ported from other projects keeps its own licence in `third_party` folders: Rust std (MIT/Apache), LLVM libc (Apache with LLVM exception), Unicode v3, mimalloc (MIT) and others, listed in `rattle/NOTICE`. Ported files carry a "Modified by Anthropic" line.
- Depending on Rattle through Bazel redistributes nothing. Vendoring Rattle, or shipping binaries that contain the compiled standard library, means carrying LICENSE and NOTICE plus those third-party notices. That last point is my reading of Apache-2.0 §4, not legal advice.

## Smallest hello world (separate repo)
```
hello/MODULE.bazel
  bazel_dep(name = "rattle")
  local_path_override(module_name = "rattle", path = "/abs/path/rattle-clone/rattle")
hello/.bazelversion
  9.3.1
hello/BUILD.bazel
  load("@rattle//bazel:rules.bzl", "rattle_binary")
  rattle_binary(name = "hello", deps = ["@rattle//library/std"])
hello/src/main.rt
  #![dialect(Rust)]
  fn main() { println!("hello"); }
```
Build and run with `cd hello && bazel run //:hello`, or `bazel build //:hello && ./bazel-bin/hello`. Add `proved = False` to skip proofs.

## Verdict
The most practical route:
1. Bootstrap `rattle` once on a real x86-64 machine with AVX2 and 32 GiB: a cloud VM or a self-hosted or large runner. Then cache `build/rattle`; a later rebuild from it takes about 45 minutes.
2. Write the harness in the Rust dialect with `proved = False`.
3. Use the native std for files, stdin/stdout/stderr, arguments and plain TCP.
4. Use C over FFI (`cc_deps`) for `posix_spawnp`/`waitpid` and for HTTPS through libcurl. Write JSON and SSE parsing yourself.

At that point nothing about the program is verified.

**Top 5 risks:**
1. Build cost: 4–6 hours natively, with no published binary. Emulated on ARM through QEMU is untested by the repo and will be much slower.
2. Every feature that defines this program (processes, TLS, HTTP) is FFI-only and voids verification.
3. Unproved builds give no safety guarantee, and the front end has known silent miscompiles.
4. It is an unmaintained research preview whose library is incomplete, and it assumes a Bazel monorepo.
5. Whether QEMU's user-mode emulator handles Rattle's runtime system calls and AVX2 code is unknown.
