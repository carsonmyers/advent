//! [`run`]: the entry point of a solution.

use crate::ctx::Ctx;
use crate::emit::Emitter;
use crate::input::Input;
use adv_protocol::Invocation;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::fmt::Display;
use std::io::{self, Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::sync::Once;

/// Stack size of the thread that runs the part functions. Deeply recursive solutions (memoized
/// DFS over thousands of states) overflow the 1 MiB Windows main-thread stack; this is only
/// reserved address space, committed as it is used.
pub const STACK_SIZE: usize = if usize::BITS >= 64 { 256 << 20 } else { 16 << 20 };

/// Exit codes used by [`run`].
pub mod exit {
    /// Bad invocation (unparseable flag value, unknown part).
    pub const USAGE: i32 = 2;
    /// The requested part panicked with `todo!()` / `unimplemented!()`.
    pub const NOT_IMPLEMENTED: i32 = 3;
    /// The requested part panicked.
    pub const PANIC: i32 = 101;
}

/// Run a solution: parse the invocation (flags, then `ADV_*` env), read stdin, call the requested
/// part and emit its answer.
///
/// * `--format ndjson` (what the companion uses): sends `hello`, gated logs/views, then `answer`.
/// * `--format plain` (the default for manual runs): prints only the answer on stdout; logs go to
///   stderr at verbosity ≥ 1. `--year`/`--day` are optional for manual runs (default 0).
/// * A panic is reported as an `error` message (with its location) and a non-zero exit; a part
///   that is still `todo!()` is reported as "not implemented yet" (exit code 3).
///
/// The parts run on a thread with a [`STACK_SIZE`] stack, which is why they must be `Send`
/// (plain `fn` items always are).
pub fn run<A, B>(part1: impl FnOnce(&Input, &mut Ctx) -> A + Send + 'static, part2: impl FnOnce(&Input, &mut Ctx) -> B + Send + 'static)
where
    A: Display,
    B: Display,
{
    let args: Vec<String> = std::env::args().skip(1).collect();
    let env = |k: &str| {
        std::env::var(k).ok().or_else(|| matches!(k, "ADV_YEAR" | "ADV_DAY").then(|| "0".to_string()))
    };
    let inv = match Invocation::parse(&args, env) {
        Ok(inv) => inv,
        Err(e) => {
            eprintln!("adv-sdk: {e}");
            std::process::exit(exit::USAGE);
        }
    };
    let mut buf = Vec::new();
    if let Err(e) = io::stdin().lock().read_to_end(&mut buf) {
        eprintln!("adv-sdk: reading stdin: {e}");
    }
    let text = String::from_utf8(buf).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    let worker = std::thread::Builder::new().name("solution".into()).stack_size(STACK_SIZE).spawn(move || {
        let out: Box<dyn Write> = Box::new(io::stdout().lock());
        run_with(inv, Input::new(text), out, Box::new(io::stderr()), part1, part2)
    });
    let code = match worker {
        Ok(h) => h.join().unwrap_or(exit::PANIC),
        Err(e) => {
            eprintln!("adv-sdk: could not start the solution thread: {e}");
            exit::PANIC
        }
    };
    let _ = io::stdout().flush();
    if code != 0 {
        std::process::exit(code);
    }
}

/// The testable core of [`run`]: everything except reading args/stdin and the thread. Returns the
/// process exit code.
pub fn run_with<A: Display, B: Display>(
    inv: Invocation,
    input: Input,
    out: Box<dyn Write>,
    err: Box<dyn Write>,
    part1: impl FnOnce(&Input, &mut Ctx) -> A,
    part2: impl FnOnce(&Input, &mut Ctx) -> B,
) -> i32 {
    let em = Emitter::new(inv.verbosity, inv.format, out, err);
    em.hello();
    let part = inv.part;
    let mut ctx = Ctx::new(inv, em.clone());
    install_hook();
    let was = ACTIVE.replace(true);
    let result = panic::catch_unwind(AssertUnwindSafe(|| match part {
        1 => Ok(part1(&input, &mut ctx).to_string()),
        2 => Ok(part2(&input, &mut ctx).to_string()),
        p => Err(format!("unknown part {p} (expected 1 or 2)")),
    }));
    ACTIVE.set(was);
    em.finish();
    match result {
        Ok(Ok(answer)) => {
            em.answer(&answer);
            0
        }
        Ok(Err(msg)) => {
            em.error(&msg);
            exit::USAGE
        }
        Err(payload) => {
            let msg = payload_message(&*payload);
            let at = LOCATION.take().map(|l| format!(" at {l}")).unwrap_or_default();
            if msg.starts_with("not yet implemented") || msg.starts_with("not implemented") {
                em.error(&format!("part {part} is not implemented yet ({msg}{at})"));
                exit::NOT_IMPLEMENTED
            } else {
                em.error(&format!("part {part} panicked{at}: {msg}"));
                exit::PANIC
            }
        }
    }
}

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static LOCATION: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Install (once) a panic hook that, on threads inside [`run_with`], records the location instead
/// of printing the default message (the SDK reports it as an `error`). Other threads keep the
/// previous hook. With `RUST_BACKTRACE` set, a backtrace is printed to stderr.
fn install_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let prev = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if ACTIVE.with(|a| a.get()) {
                let loc = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
                LOCATION.with(|l| *l.borrow_mut() = loc);
                if std::env::var("RUST_BACKTRACE").is_ok_and(|v| v != "0") {
                    eprintln!("{}", std::backtrace::Backtrace::force_capture());
                }
            } else {
                prev(info);
            }
        }));
    });
}

fn payload_message(p: &(dyn Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}
