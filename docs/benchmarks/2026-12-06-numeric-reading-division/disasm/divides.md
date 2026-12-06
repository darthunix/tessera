# Divisions in the machine code of reading a numeric

The first candidate (try1.patch) against the base 41a14d39. The
second candidate was counted, not disassembled.

## ARM: the kernels module

`tessera-bench --base origin/main --disasm --module kernels`, both
sides with one codegen unit (report.txt, run disasm-tFwuhk). Each
function the report marks changed, with its `udiv` before and its
`udiv` and `umulh` after:

```text
udiv  4 -> 0, umulh 21  <core::panic::unwind_safe::AssertUnwindSafe<tessera_capi::c::table::tess_table_accumulate_sums::{closure#0}> as core::op
udiv  1 -> 0, umulh  2  <tessera_capi::c::source::Input<tessera_capi::c::decimal::Column, tessera_kernels::decimal::Arg>>::new
udiv  5 -> 0, umulh 18  _tess_decimal_extreme
udiv  4 -> 0, umulh  8  _tess_decimal_read
udiv  1 -> 0, umulh  2  _tess_decimal_read_datum
udiv  2 -> 0, umulh 13  _tess_decimal_sum
udiv  2 -> 0, umulh  4  _tess_decimal_to_int4
udiv  2 -> 0, umulh  4  _tess_decimal_to_int8
udiv  1 -> 0, umulh  4  _tess_table_accumulate_extremes
udiv  8 -> 0, umulh 16  tessera_kernels::decimal::compute::<tessera_capi::c::decimal::Plain, tessera_capi::c::decimal::Plain>
udiv  8 -> 0, umulh 16  tessera_kernels::decimal::compute::<tessera_capi::c::decimal::Plain, tessera_capi::c::decimal::Side>
udiv  5 -> 0, umulh 10  tessera_kernels::decimal::compute::<tessera_capi::c::decimal::Plain, tessera_capi::c::source::Constant<tessera_kernels::
udiv  8 -> 0, umulh 16  tessera_kernels::decimal::compute::<tessera_capi::c::decimal::Side, tessera_capi::c::decimal::Plain>
udiv  8 -> 0, umulh 16  tessera_kernels::decimal::compute::<tessera_capi::c::decimal::Side, tessera_capi::c::decimal::Side>
udiv  5 -> 0, umulh 10  tessera_kernels::decimal::compute::<tessera_capi::c::decimal::Side, tessera_capi::c::source::Constant<tessera_kernels::d
udiv  3 -> 0, umulh  6  tessera_kernels::decimal::compute::<tessera_capi::c::source::Constant<tessera_kernels::decimal::Arg>, tessera_capi::c::d
udiv  3 -> 0, umulh  6  tessera_kernels::decimal::compute::<tessera_capi::c::source::Constant<tessera_kernels::decimal::Arg>, tessera_capi::c::d
udiv  2 -> 0, umulh  6  tessera_kernels::decimal::filter::<tessera_capi::c::decimal::Plain, tessera_capi::c::decimal::Plain>
udiv  2 -> 0, umulh  6  tessera_kernels::decimal::filter::<tessera_capi::c::decimal::Plain, tessera_capi::c::decimal::Side>
udiv  1 -> 0, umulh  4  tessera_kernels::decimal::filter::<tessera_capi::c::decimal::Plain, tessera_capi::c::source::Constant<tessera_kernels::d
udiv  2 -> 0, umulh  6  tessera_kernels::decimal::filter::<tessera_capi::c::decimal::Side, tessera_capi::c::decimal::Plain>
udiv  2 -> 0, umulh  6  tessera_kernels::decimal::filter::<tessera_capi::c::decimal::Side, tessera_capi::c::decimal::Side>
udiv  1 -> 0, umulh  4  tessera_kernels::decimal::filter::<tessera_capi::c::decimal::Side, tessera_capi::c::source::Constant<tessera_kernels::de
udiv  1 -> 0, umulh  4  tessera_kernels::decimal::filter::<tessera_capi::c::source::Constant<tessera_kernels::decimal::Arg>, tessera_capi::c::de
udiv  1 -> 0, umulh  4  tessera_kernels::decimal::filter::<tessera_capi::c::source::Constant<tessera_kernels::decimal::Arg>, tessera_capi::c::de
udiv  1 -> 0, umulh  5  tessera_kernels::decimal::read_long
```

The path of one value with cents in `_tess_decimal_read`, before:

```text
mov	x8, #0x0                ; =0
cmp	w2, #0x0
cneg	w9, w2, mi
cmp	w9, #0x12
b.hi	<_tess_decimal_read+0x568>
adrp	x10, ADDR
add	x10, x10, LO12
ldr	x9, [x10, w9, uxtw #3]
tbz	w2, #0x1f, <_tess_decimal_read+0x544>
udiv	x1, x8, x9
mul	x9, x1, x9
cmp	x9, x8
b.eq	<_tess_decimal_read+0x554>
b	<_tess_decimal_read+0x568>
```

and after:

```text
mov	x8, #0x0                ; =0
cmp	w2, #0x0
cneg	w10, w2, mi
cmp	w10, #0x12
b.hi	<_tess_decimal_read+0x568>
adrp	x9, ADDR
add	x9, x9, LO12
mov	w11, #0x18              ; =24
umaddl	x11, w10, w11, x9
ldr	x9, [x11]
tbz	w2, #0x1f, <_tess_decimal_read+0x544>
ldr	w12, [x11, #0x10]
ldr	x11, [x11, #0x8]
lsr	x10, x8, x10
umulh	x10, x11, x10
lsr	x1, x10, x12
mul	x9, x1, x9
cmp	x9, x8
b.eq	<_tess_decimal_read+0x554>
```

## x86-64: the C entry points

`cargo build --release --locked --target x86_64-apple-darwin -p
tessera-capi` at both sides, then `llvm-objdump -d` of
`libtessera_capi.a`, counting the `div` instructions of each
function whose name holds "decimal": the base has 95 in 31
functions. The candidate keeps 9 in 2 of them, `Decimal::write` and
the standard library's formatting of a `Duration`, neither on a path
that reads a numeric: the 86 in the other 29 are gone. These are
divide instructions of 64 bits. The division of 128 bits in
`read_long`, for a value past 1.8 * 10^19 before its scale, is a call
to the compiler's library routine, which neither count sees, and the
candidate leaves it as it is.

```text
candidate: 1 <__RNvMNtCs9r2NhVGdek0_15tessera_kernels7decimalNtB2_7Decimal5write>:
candidate: 8 <__RNvNvXsa_NtCsjLnd7uqfVBb_4core4timeNtB7_8DurationNtNtB9_3fmt5Debug3fmt11fmt_decimal>:
```
