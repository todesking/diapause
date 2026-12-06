# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The `diapause`, `diapause-macro`, and `diapause-macro-core` crates are
versioned and released together; this changelog covers all three.

## [Unreleased]

### Fixed

- A panic in the body of a coroutine that never yields now leaves the
  state `Poisoned`, as documented, instead of `Done`. Such coroutines
  previously omitted the `Poisoned` variant and used `Done` as
  `__drive`'s placeholder, so a caller that caught the unwind saw
  `status() == Done` and `is_done() == true` and would conclude that the
  coroutine had completed and returned a value. The generated `State`
  enum of a yieldless coroutine gains a `Poisoned` variant.
- A `for` loop over a `RangeInclusive` that is not written as an
  `a..=b` literal at the loop (an argument or a binding whose type is
  spelled `RangeInclusive<T>`, `core::ops::RangeInclusive<T>`, etc.)
  now stores its iterator in the exhaustion-preserving wrapper, like
  literal heads already did. Previously a state serialized right after
  the final element re-yielded that element forever after the round
  trip on older std, and at the type's maximum restarted from 0 on
  newer std. The state field type of such loops changes, so previously
  persisted states of them no longer deserialize.

## [0.2.0] - 2026-08-04

### Added

- `yield_all_resume!(sub, rv)` delegation to an already-started
  coroutine: enters via `resume(rv)` instead of `start()` and then
  forwards yields and resume values exactly like `yield_all!`. The
  resume value may be any yield-free expression; it is consumed before
  the first suspension and never stored in the state.
- Boxed delegation: a `box` modifier on both delegation macros
  (`yield_all!(box sub)`, `yield_all_resume!(box sub, rv)`) stores the
  delegate boxed in the state, making recursive delegation
  representable. Boxing is lazy — the delegate is started unboxed and
  boxed only if it actually suspends, so completing on entry never
  allocates. Gated behind a new `alloc` feature (enabled by default),
  which also adds a `Coroutine` forwarding impl for `Box<C>`.
- `yield_all!` now takes a direct call of a coroutine function as its
  operand (`yield_all!(sub(x))`), not only a variable: the delegate's
  type is derived from the callee path as `sub::State`, with a
  turbofish carried over as its type arguments (`sub::<u32>(x)` gives
  `sub::State<u32>`). The `box` modifier, a trailing `?`, and every
  supported position compose with the new form. A callee that is not a
  coroutine leaves `sub::State` unresolved — a compile error, not a
  silently wrong program; a generic coroutine called without a
  turbofish and a coroutine taking a reference still need the two-line
  form. `yield_all_resume!` keeps the variable-only operand, since a
  freshly called coroutine is never started.
- The `?` operator can now be applied directly to a delegation
  (`let v: T = yield_all!(sub)?;`, `yield_all_resume!(sub, rv)?;`,
  `box` modifier included) in every position the macros support: a
  whole `let` initializer, an expression statement (Ok value
  discarded), and the function's trailing expression.
- The completion value of a delegation no longer needs a type
  annotation: `let r = yield_all!(sub);` derives the binding's type
  from the operand as `<SubTy as Coroutine<R>>::Return`. An explicit
  annotation still wins.
- Delegation at expression tails is now part of the documented
  contract: `yield_all!` / `yield_all_resume!` may be the trailing
  expression of a block, an `if`/`else` branch, or a match arm that is
  itself in a supported position (recursively), optionally followed by
  `?` — including the unbraced arm form `pat => yield_all!(sub)?`,
  which previously failed with the position error. The position errors
  name the tail positions.

### Fixed

- Statement-position `return` now ends its basic block in the control
  flow graph instead of leaving a false fall-through edge behind.
  Previously, code like `if cond { yield_!(..); return v; }` followed by
  more statements kept variables that are dead on the returning path
  alive across the false edge, storing them in state variants and
  triggering unused-variable warnings in the generated resume arms
  (breaking `-D warnings` builds); the stale loop backedge after a
  `return` out of a yielding loop could likewise make rustc reject moves
  of loop-state variables that plain Rust accepts. A `yield_!` in a
  `return` value with a pure prefix (`return yield_!(x);`) now hoists
  like other expression positions.
- A deliberately diverging completion expression — `unreachable!()` as
  the tail after a yield that is never resumed, a call to a `-> !`
  helper, the same inside a `return` — no longer trips
  `clippy::diverging_sub_expression` on the user's own span, which broke
  `-D warnings` builds. The lint is suppressed only on the generated
  completion binding.
- A body whose every reachable path ends in an explicit `return` (with
  the diverging paths containing yields) no longer produces the
  documented `E0308: expected <ret>, found ()` on the unreachable
  implicit tail; the `unreachable!()` workaround is no longer needed.
- A `?` inside the value of an expression-position `return` — typically
  an unbraced match-arm body such as
  `CoroutineState::Complete(result) => return Ok(result?)` in a manual
  driver loop — no longer produces an E0308
  (`expected <ret>, found CoroutineState<..>`) in the generated code.
  The `?`'s synthesized exit was re-parsed while the enclosing return
  was rewritten and then wrapped in a second completion; such returns
  are now handed to lowering like statement-position ones and terminate
  their block (no false fall-through edge) instead.

## [0.1.0] - 2026-07-25

Initial release.

### Added

- `#[diapause::coroutine]` attribute that rewrites a function into a
  state machine enum implementing the `Coroutine` trait, on stable Rust
  with no `async`, no `Pin`, no allocation, and no unsafe code.
- `yield_!` suspension points inside `if` / `if let` / `match` / `loop` /
  `while` / `while let` / `for` and the diverging block of `let ... else`,
  at any nesting depth, combined with `break` / `continue` (including
  labeled forms), early `return`, and the `?` operator on `Result` and
  `Option`.
- Expression-position `yield_!` with a pure prefix (hoisted into its own
  `let`), and value-producing yield-containing control flow as a `let`
  initializer or the function's trailing expression.
- `yield_all!` delegation to another coroutine (the analogue of Python's
  `yield from`), with the nested state stored by value so `Clone` and
  serde derives compose.
- `Coroutine` trait with `start` / `resume` / `status` / `is_started` /
  `is_done` and non-panicking `try_start` / `try_resume`, plus a
  forwarding impl for `&mut C`.
- `CoroutineState` and `CoroutineStatus` enums, including `Poisoned`
  tracking for coroutines that panicked mid-transition.
- `Iter` adapter implementing `Iterator` (and `FusedIterator`) for
  `resume = ()` coroutines, and a generated `IntoIterator` impl so such
  coroutines can be passed directly to `for` loops.
- `#[derive(...)]` forwarding onto the generated state enum, enabling
  `Clone` snapshots and serde persistence of suspended coroutines.
- Source fingerprinting: `State::FINGERPRINT`, the `fingerprint`
  attribute flag, the `Fingerprinted` trait, and `FingerprintMismatch`
  for validating persisted states against the coroutine source.
- `no_std` support (no `alloc` required).
- In-place resume arms: when every suspension reachable from a resume
  point re-enters the same state variant (the typical
  `loop { yield_!(..); .. }` hot path), `resume` updates the stored
  variables through `&mut self` instead of moving the whole state enum
  out and back, so resuming cost does not scale with the size of the
  state; the `large_state` benchmark (a `[u64; 32]` buffer live across
  every yield) performs on par with a handwritten state machine.
  Ineligible shapes fall back to the general move-out codegen
  automatically, and the state enum's public shape and serde
  representation are identical either way. A panic inside an in-place
  resume arm leaves the partially updated `Suspended` state behind
  instead of `Poisoned` (resuming it is memory-safe but unspecified);
  everywhere else panics poison.
- `in_place = false` attribute argument to disable the optimization per
  coroutine, restoring the poison-on-panic guarantee everywhere.

[Unreleased]: https://github.com/todesking/diapause/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/todesking/diapause/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/todesking/diapause/releases/tag/v0.1.0
