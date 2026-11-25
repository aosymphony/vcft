;; A module that says hello and then sleeps a second at a time, for ever —
;; what `aoex vcft start container --target wasm:///user/<name>?module=…`
;; runs in the live test of the wasmtime engine (WASI preview 1).
(module
  (import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "poll_oneoff" (func $poll_oneoff (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 8) "hello from a wasm module\n")
  (func (export "_start")
    ;; iovec at 64: the text at 8, 25 bytes
    (i32.store (i32.const 64) (i32.const 8))
    (i32.store (i32.const 68) (i32.const 25))
    (drop (call $fd_write (i32.const 1) (i32.const 64) (i32.const 1) (i32.const 80)))
    ;; a clock subscription at 128: tag 0 (clock) at +8, the monotonic clock (1) at +16, one second at +24
    (i64.store (i32.const 128) (i64.const 1))
    (i32.store8 (i32.const 136) (i32.const 0))
    (i32.store (i32.const 144) (i32.const 1))
    (i64.store (i32.const 152) (i64.const 1000000000))
    (i64.store (i32.const 160) (i64.const 0))
    (i32.store16 (i32.const 168) (i32.const 0))
    (loop $again
      (drop (call $poll_oneoff (i32.const 128) (i32.const 200) (i32.const 1) (i32.const 240)))
      (br $again))))
