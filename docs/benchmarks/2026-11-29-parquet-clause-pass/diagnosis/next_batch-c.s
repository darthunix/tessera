
c.dylib:	file format mach-o arm64

Disassembly of section __TEXT,__text:

0000000000005470 <_next_batch>:
      	stp	d13, d12, [sp, #-0x90]!
      	stp	d11, d10, [sp, #0x10]
      	stp	d9, d8, [sp, #0x20]
      	stp	x28, x27, [sp, #0x30]
      	stp	x26, x25, [sp, #0x40]
      	stp	x24, x23, [sp, #0x50]
      	stp	x22, x21, [sp, #0x60]
      	stp	x20, x19, [sp, #0x70]
      	stp	x29, x30, [sp, #0x80]
      	add	x29, sp, #0x80
      	sub	sp, sp, #0x410
      	adrp	x8, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x8, [x8, #0xf38]
      	ldr	x8, [x8]
      	stur	x8, [x29, #-0x98]
      	ldrb	w8, [x0, #0x174]
      	tbz	w8, #0x0, 0x54bc <_next_batch+0x4c>
      	mov	x24, #0x0               ; =0
      	b	0x647c <_next_batch+0x100c>
      	mov	x26, x0
      	ldr	x25, [x0, #0x110]
      	add	x24, x0, #0x190
      	ldrb	w8, [x0, #0x2c0]
      	str	x0, [sp, #0x140]
      	tbnz	w8, #0x0, 0x5734 <_next_batch+0x2c4>
      	ldr	w8, [x26, #0x2b0]
      	cmp	w8, #0x1
      	b.lt	0x5734 <_next_batch+0x2c4>
      	stp	x25, x24, [sp, #0x10]
      	ldr	x19, [x26, #0x80]
      	ldr	x0, [x26, #0x2c8]
      	bl	0x642f8c <_writev+0x642f8c>
      	ldr	w8, [x26, #0x2b0]
      	cmp	w8, #0x1
      	b.lt	0x5728 <_next_batch+0x2b8>
      	mov	x20, #0x0               ; =0
      	mov	w21, #0x58              ; =88
      	adrp	x24, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x24, [x24, #0x9a8]
      	mov	w25, #0x1               ; =1
      	b	0x5564 <_next_batch+0xf4>
      	ldr	w8, [x27, #0x10]
      	sxtw	x9, w22
      	cmp	w8, #0x15
      	sxth	x10, w22
      	csel	x10, x22, x10, ne
      	cmp	w8, #0x17
      	csel	x10, x9, x10, eq
      	cmp	w8, #0x43a
      	csel	x8, x9, x10, eq
      	ldr	x9, [x28]
      	str	x8, [x9]
      	str	x26, [x24]
      	ldr	x0, [x19, #0x28]
      	bl	0x642f8c <_writev+0x642f8c>
      	ldr	x23, [sp, #0x140]
      	add	x20, x20, #0x1
      	ldrsw	x8, [x23, #0x2b0]
      	cmp	x20, x8
      	mov	x26, x23
      	b.ge	0x5728 <_next_batch+0x2b8>
      	ldr	x8, [x26, #0x2a8]
      	mov	x23, x26
      	madd	x27, x20, x21, x8
      	mov	x22, x27
      	str	wzr, [x22, #0x38]!
      	mov	x28, x27
      	str	xzr, [x28, #0x28]!
      	str	xzr, [x27, #0x30]
      	stp	xzr, xzr, [x27, #0x40]
      	ldr	x0, [x27, #0x20]
      	cbz	x0, 0x5550 <_next_batch+0xe0>
      	ldr	x8, [x19, #0x28]
      	ldr	x26, [x24]
      	str	x8, [x24]
      	ldr	x8, [x0, #0x20]
      	add	x2, sp, #0x160
      	mov	x1, x19
      	blr	x8
      	ldr	x8, [x23, #0x2c8]
      	str	x8, [x24]
      	ldr	w8, [x27, #0x4]
      	cmp	w8, #0x9
      	b.lt	0x55d0 <_next_batch+0x160>
      	ldrb	w8, [sp, #0x160]
      	tbz	w8, #0x0, 0x56b4 <_next_batch+0x244>
      	mov	x22, #0x0               ; =0
      	b	0x56bc <_next_batch+0x24c>
      	cmp	w8, #0x6
      	b.ne	0x56f4 <_next_batch+0x284>
      	ldrb	w8, [sp, #0x160]
      	tbnz	w8, #0x0, 0x5540 <_next_batch+0xd0>
      	bl	0x643970 <_writev+0x643970>
      	mov	x23, x0
      	ldr	w0, [x27, #0x10]
      	add	x1, sp, #0x1e0
      	add	x2, sp, #0x158
      	add	x3, sp, #0x157
      	bl	0x6435c8 <_writev+0x6435c8>
      	ldr	w1, [x27, #0x10]
      	add	x8, sp, #0x1e0
      	ldrsh	w2, [x8]
      	ldrb	w3, [sp, #0x158]
      	ldrsb	w4, [sp, #0x157]
      	add	x5, sp, #0x2e8
      	add	x6, sp, #0x268
      	mov	x0, x23
      	add	x23, sp, #0x1e0
      	mov	x7, x22
      	bl	0x6432e0 <_writev+0x6432e0>
      	ldr	w8, [x27, #0x38]
      	cmp	w8, #0x1
      	csinc	w1, w8, wzr, gt
      	mov	w0, #0x8                ; =8
      	bl	0x643940 <_writev+0x643940>
      	str	x0, [x27, #0x28]
      	ldr	x8, [x23, #0x88]
      	str	x8, [x27, #0x30]
      	ldr	w8, [x27, #0x38]
      	cmp	w8, #0x1
      	b.lt	0x5540 <_next_batch+0xd0>
      	mov	x8, #0x0                ; =0
      	b	0x56a0 <_next_batch+0x230>
      	ldr	x9, [x23, #0x108]
      	ldr	x9, [x9, x8, lsl #3]
      	ldr	w10, [x27, #0x10]
      	sxtw	x11, w9
      	cmp	w10, #0x15
      	sxth	x12, w9
      	csel	x9, x9, x12, ne
      	cmp	w10, #0x17
      	csel	x9, x11, x9, eq
      	cmp	w10, #0x43a
      	csel	x9, x11, x9, eq
      	ldr	x10, [x28]
      	str	x9, [x10, x8, lsl #3]
      	add	x8, x8, #0x1
      	ldrsw	x9, [x22]
      	cmp	x8, x9
      	b.ge	0x5540 <_next_batch+0xd0>
      	ldr	x9, [x23, #0x88]
      	ldrb	w9, [x9, x8]
      	tbz	w9, #0x0, 0x565c <_next_batch+0x1ec>
      	mov	x9, #0x0                ; =0
      	b	0x5688 <_next_batch+0x218>
      	bl	0x64397c <_writev+0x64397c>
      	mov	x22, x0
      	str	w25, [x27, #0x38]
      	mov	w0, #0x1                ; =1
      	bl	0x64391c <_writev+0x64391c>
      	str	x0, [x27, #0x30]
      	ldrb	w8, [sp, #0x160]
      	strb	w8, [x0]
      	cbz	x22, 0x5540 <_next_batch+0xd0>
      	add	x8, x22, #0x4
      	str	x8, [x27, #0x40]
      	ldr	w8, [x22]
      	lsr	x8, x8, #2
      	sub	x8, x8, #0x4
      	str	x8, [x27, #0x48]
      	b	0x5540 <_next_batch+0xd0>
      	mov	x22, x0
      	str	w25, [x27, #0x38]
      	mov	w0, #0x8                ; =8
      	bl	0x64391c <_writev+0x64391c>
      	str	x0, [x27, #0x28]
      	mov	w0, #0x1                ; =1
      	bl	0x64391c <_writev+0x64391c>
      	str	x0, [x27, #0x30]
      	ldrb	w8, [sp, #0x160]
      	strb	w8, [x0]
      	tbz	w8, #0x0, 0x5514 <_next_batch+0xa4>
      	mov	x8, #0x0                ; =0
      	b	0x5538 <_next_batch+0xc8>
      	mov	w8, #0x1                ; =1
      	strb	w8, [x26, #0x2c0]
      	ldp	x25, x24, [sp, #0x10]
      	str	xzr, [sp, #0xa0]
      	add	x8, x26, #0x1e4
      	str	x8, [sp, #0x38]
      	add	x23, sp, #0x160
      	add	x8, x23, #0x20
      	str	x8, [sp, #0xf0]
      	mov	x27, #-0x1              ; =-1
      	adrp	x8, 0x660000 <_anon.da49bfc92e51405ca87292a2829dbad2.0+0x282f>
      	ldr	q5, [x8, #0xf70]
      	mov	w8, #0x80               ; =128
      	dup.2d	v0, x8
      	mov	w8, #0x100              ; =256
      	dup.2d	v1, x8
      	mov	w8, #0x180              ; =384
      	dup.2d	v2, x8
      	mov	w8, #0x40               ; =64
      	dup.2d	v3, x8
      	mov	w8, #0x200              ; =512
      	dup.2d	v4, x8
      	add	x21, sp, #0x1e0
      	stp	q1, q0, [sp, #0x80]
      	stp	q3, q2, [sp, #0x60]
      	stp	q5, q4, [sp, #0x40]
      	b	0x579c <_next_batch+0x32c>
      	mov	w19, #0x0               ; =0
      	cbnz	w19, 0x61a4 <_next_batch+0xd34>
      	adrp	x8, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x8, [x8, #0xa30]
      	ldr	w8, [x8]
      	cbnz	w8, 0x618c <_next_batch+0xd1c>
      	ldrb	w8, [x25, #0xb9]
      	cmp	w8, #0x1
      	b.ne	0x58bc <_next_batch+0x44c>
      	ldr	x19, [x26, #0x178]
      	mov	x0, x25
      	bl	0x6f84 <_parquet_scan_group_rows>
      	cmp	x19, x0
      	b.hs	0x58bc <_next_batch+0x44c>
      	mov	x0, x25
      	bl	0x6f84 <_parquet_scan_group_rows>
      	ldr	x8, [x26, #0x178]
      	and	x17, x8, #0xfffffffffffffc00
      	add	x9, x17, #0x400
      	cmp	x0, x9
      	csel	x9, x0, x9, lo
      	ldr	x10, [x25, #0x90]
      	str	x17, [sp, #0xa0]
      	cbz	x10, 0x6120 <_next_batch+0xcb0>
      	cmp	x9, x8
      	b.ls	0x6148 <_next_batch+0xcd8>
      	mov	w19, #0x0               ; =0
      	ldr	w10, [x26, #0x170]
      	ldr	x16, [sp, #0x38]
      	b	0x5814 <_next_batch+0x3a4>
      	cmp	x8, x9
      	b.hs	0x6144 <_next_batch+0xcd4>
      	cmp	w19, w10
      	b.ge	0x6144 <_next_batch+0xcd4>
      	ldr	x11, [x25, #0x90]
      	cbz	x11, 0x5830 <_next_batch+0x3c0>
      	lsr	x12, x8, #6
      	ldr	x12, [x11, x12, lsl #3]
      	b	0x5834 <_next_batch+0x3c4>
      	mov	x12, #-0x1              ; =-1
      	lsl	x13, x27, x8
      	and	x11, x8, #0xffffffffffffffc0
      	sub	x14, x9, x11
      	lsl	x15, x27, x14
      	cmp	x14, #0x40
      	csinv	x14, x27, x15, hs
      	and	x12, x13, x12
      	ands	x12, x14, x12
      	b.eq	0x58a0 <_next_batch+0x430>
      	sxtw	x19, w19
      	ldrsw	x10, [x26, #0x170]
      	cmp	x19, x10
      	b.ge	0x58a0 <_next_batch+0x430>
      	rbit	x10, x12
      	clz	x10, x10
      	orr	x10, x10, x11
      	sub	w13, w10, w17
      	strh	w13, [x16, x19, lsl #1]
      	add	x13, x19, #0x1
      	add	x10, x10, #0x1
      	str	x10, [x26, #0x178]
      	sub	x10, x12, #0x1
      	mov	x19, x13
      	ands	x12, x10, x12
      	b.ne	0x585c <_next_batch+0x3ec>
      	ldr	w10, [x26, #0x170]
      	mov	x19, x13
      	cmp	w19, w10
      	b.ge	0x580c <_next_batch+0x39c>
      	add	x8, x11, #0x40
      	cmp	x8, x9
      	csel	x11, x8, x9, lo
      	str	x11, [x26, #0x178]
      	b	0x580c <_next_batch+0x39c>
      	mov	x0, x25
      	bl	0x6f9c <_parquet_scan_next_group>
      	mov	w11, #0x61b0            ; =25008
      	tbz	w0, #0x0, 0x6194 <_next_batch+0xd24>
      	str	xzr, [x26, #0x178]
      	ldr	w8, [x25, #0x28]
      	cmp	w8, #0x1
      	b.lt	0x5924 <_next_batch+0x4b4>
      	mov	x8, #0x0                ; =0
      	mov	x9, #0x0                ; =0
      	ldr	x10, [x26, #0x120]
      	str	x27, [x10, x8]
      	ldr	x10, [x26, #0x120]
      	add	x10, x10, x8
      	str	x27, [x10, #0x8]
      	ldr	x10, [x26, #0x120]
      	add	x10, x10, x8
      	str	xzr, [x10, #0x61a0]
      	ldr	x10, [x26, #0x120]
      	add	x10, x10, x8
      	str	xzr, [x10, #0x61a8]
      	add	x9, x9, #0x1
      	ldrsw	x10, [x25, #0x28]
      	add	x8, x8, x11
      	cmp	x9, x10
      	b.lt	0x58e4 <_next_batch+0x474>
      	ldr	w8, [x26, #0x2b0]
      	cmp	w8, #0x0
      	b.le	0x5794 <_next_batch+0x324>
      	ldr	x19, [x26, #0x110]
      	mov	x0, x26
      	bl	0x64d4 <_make_tests>
      	ldr	w8, [x26, #0x2b0]
      	cmp	w8, #0x1
      	b.lt	0x5794 <_next_batch+0x324>
      	mov	x20, #0x0               ; =0
      	mov	x22, #0x0               ; =0
      	ldr	x8, [x26, #0x2a8]
      	ldp	x9, x10, [x19, #0x58]
      	ldr	x0, [x9, #0x8]
      	add	x8, x8, x20
      	ldrsw	x9, [x8, #0x18]
      	ldr	x1, [x10, x9, lsl #3]
      	ldr	x2, [x19, #0x78]
      	ldr	x3, [x8, #0x50]
      	add	x5, sp, #0x268
      	add	x6, sp, #0x2e8
      	mov	w4, #0x0                ; =0
      	bl	0x1b13c <_tess_parquet_group_ruled_out>
      	tbz	w0, #0x0, 0x64c4 <_next_batch+0x1054>
      	ldrb	w8, [sp, #0x268]
      	tbnz	w8, #0x0, 0x6104 <_next_batch+0xc94>
      	add	x22, x22, #0x1
      	ldrsw	x8, [x26, #0x2b0]
      	add	x20, x20, #0x58
      	cmp	x22, x8
      	b.lt	0x5950 <_next_batch+0x4e0>
      	cmp	w8, #0x1
      	b.lt	0x5794 <_next_batch+0x324>
      	mov	x20, #0x0               ; =0
      	mov	x22, #0x0               ; =0
      	ldr	x8, [x26, #0x2a8]
      	ldp	x9, x10, [x19, #0x58]
      	ldr	x0, [x9, #0x8]
      	add	x8, x8, x20
      	ldrsw	x9, [x8, #0x18]
      	ldr	x1, [x10, x9, lsl #3]
      	ldr	x2, [x19, #0x78]
      	ldr	x3, [x8, #0x50]
      	add	x5, sp, #0x268
      	add	x6, sp, #0x2e8
      	mov	w4, #0x1                ; =1
      	bl	0x1b13c <_tess_parquet_group_ruled_out>
      	cbz	w0, 0x64c4 <_next_batch+0x1054>
      	ldrb	w8, [sp, #0x268]
      	tbnz	w8, #0x0, 0x6104 <_next_batch+0xc94>
      	add	x22, x22, #0x1
      	ldrsw	x8, [x26, #0x2b0]
      	add	x20, x20, #0x58
      	cmp	x22, x8
      	b.lt	0x59b0 <_next_batch+0x540>
      	cmp	w8, #0x1
      	b.lt	0x5794 <_next_batch+0x324>
      	stp	x25, x24, [sp, #0x10]
      	ldr	x20, [x26, #0x110]
      	mov	x0, x20
      	bl	0x6f84 <_parquet_scan_group_rows>
      	mov	x22, x0
      	add	x8, x0, #0x3f
      	lsr	x9, x8, #3
      	and	x9, x9, #0x1ffffffffffffff8
      	cmp	x8, #0x7f
      	mov	w8, #0x8                ; =8
      	csel	x1, x9, x8, hi
      	ldr	x0, [x20, #0x48]
      	bl	0x642f68 <_writev+0x642f68>
      	str	x0, [sp, #0xe0]
      	cmp	x22, #0x0
      	cset	w25, ne
      	mov	x0, x26
      	bl	0x64d4 <_make_tests>
      	lsr	x19, x22, #6
      	cmp	x22, #0x40
      	b.lo	0x5a6c <_next_batch+0x5fc>
      	lsl	x2, x19, #3
      	ldr	x0, [sp, #0xe0]
      	mov	w1, #0xff               ; =255
      	bl	0x643880 <_writev+0x643880>
      	ands	x8, x22, #0x3f
      	b.eq	0x5a84 <_next_batch+0x614>
      	lsl	x8, x27, x8
      	mvn	x8, x8
      	ldr	x9, [sp, #0xe0]
      	str	x8, [x9, x19, lsl #3]
      	cbz	x22, 0x6154 <_next_batch+0xce4>
      	ldr	w8, [x26, #0x2b0]
      	cmp	w8, #0x1
      	b.lt	0x6154 <_next_batch+0xce4>
      	mov	w24, #0x0               ; =0
      	sub	x8, x22, #0x1
      	lsr	x8, x8, #6
      	add	x8, x8, #0x1
      	stp	x8, x20, [sp, #0xa8]
      	and	x8, x8, #0x7fffffffffffff8
      	str	x8, [sp, #0x30]
      	lsl	x8, x8, #6
      	str	x8, [sp, #0x8]
      	dup.2d	v0, x22
      	str	q0, [sp, #0x20]
      	ldr	x8, [sp, #0xe0]
      	add	x8, x8, #0x20
      	stp	x22, x8, [sp, #0xd0]
      	b	0x5afc <_next_batch+0x68c>
      	ldr	x0, [sp, #0xb8]
      	bl	0x642f74 <_writev+0x642f74>
      	ldr	x26, [sp, #0x140]
      	ldr	w8, [x26, #0x2b0]
      	ldr	x24, [sp, #0xc0]
      	cmp	w24, w8
      	cset	w8, lt
      	and	w8, w8, w25
      	mov	x27, #-0x1              ; =-1
      	ldr	x20, [sp, #0xb0]
      	tbz	w8, #0x0, 0x6154 <_next_batch+0xce4>
      	ldr	x8, [x26, #0x2a8]
      	ldr	x9, [x26, #0x2b8]
      	ldrsw	x9, [x9, w24, sxtw #2]
      	mov	w10, #0x58              ; =88
      	smaddl	x8, w9, w10, x8
      	ldr	w19, [x8, #0x18]
      	ldr	x0, [x20, #0x48]
      	adrp	x1, 0x644000 <_writev+0x644000>
      	add	x1, x1, #0x17a
      	mov	x2, #0x0                ; =0
      	mov	w3, #0x400              ; =1024
      	mov	w4, #0x2000             ; =8192
      	bl	0x642e00 <_writev+0x642e00>
      	mov	x25, x0
      	cmp	w24, #0x1
      	mov	x16, x24
      	b.lt	0x5b78 <_next_batch+0x708>
      	ldr	x8, [sp, #0xe0]
      	ldr	x8, [x8]
      	and	x10, x8, #0x1
      	cmp	x22, #0x1c1
      	ldp	q31, q30, [sp, #0x80]
      	ldp	q9, q8, [sp, #0x60]
      	movi.2d	v10, #0xffffffffffffffff
      	movi.16b	v11, #0x1
      	ldr	q12, [sp, #0x50]
      	b.hs	0x5b84 <_next_batch+0x714>
      	mov	x13, #0x0               ; =0
      	mov	x9, #0x0                ; =0
      	mov	x8, #0x0                ; =0
      	b	0x5ccc <_next_batch+0x85c>
      	mov	w24, #0x0               ; =0
      	ldr	x3, [sp, #0xe0]
      	b	0x5d3c <_next_batch+0x8cc>
      	dup.2d	v5, x10
      	movi.2d	v0, #0000000000000000
      	ldr	x8, [sp, #0xd8]
      	ldr	x11, [sp, #0x30]
      	mov	x9, x11
      	ldr	q1, [sp, #0x40]
      	movi.2d	v2, #0000000000000000
      	movi.2d	v3, #0000000000000000
      	movi.2d	v4, #0000000000000000
      	ldr	q13, [sp, #0x20]
      	ldp	q6, q7, [x8, #-0x20]
      	ldp	q16, q17, [x8], #0x40
      	add.2d	v18, v6, v6
      	add.2d	v19, v7, v7
      	add.2d	v20, v16, v16
      	add.2d	v21, v17, v17
      	sub.2d	v22, v13, v1
      	sub.2d	v23, v22, v30
      	sub.2d	v24, v22, v31
      	sub.2d	v25, v22, v8
      	ushl.2d	v26, v10, v22
      	ushl.2d	v27, v10, v23
      	ushl.2d	v28, v10, v24
      	ushl.2d	v29, v10, v25
      	cmhs.2d	v22, v22, v9
      	orn.16b	v22, v22, v26
      	cmhs.2d	v23, v23, v9
      	orn.16b	v23, v23, v27
      	cmhs.2d	v24, v24, v9
      	orn.16b	v24, v24, v28
      	cmhs.2d	v25, v25, v9
      	orn.16b	v25, v25, v29
      	ushr.2d	v26, v6, #0x3f
      	ushr.2d	v27, v7, #0x3f
      	ushr.2d	v28, v16, #0x3f
      	ext.16b	v29, v5, v26, #0x8
      	ushr.2d	v5, v17, #0x3f
      	ext.16b	v26, v26, v27, #0x8
      	ext.16b	v27, v27, v28, #0x8
      	ext.16b	v28, v28, v5, #0x8
      	orr.16b	v18, v18, v29
      	orr.16b	v19, v19, v26
      	orr.16b	v20, v20, v27
      	orr.16b	v21, v21, v28
      	eor.16b	v6, v18, v6
      	eor.16b	v7, v19, v7
      	eor.16b	v16, v20, v16
      	eor.16b	v17, v21, v17
      	and.16b	v6, v6, v22
      	and.16b	v7, v7, v23
      	and.16b	v16, v16, v24
      	and.16b	v17, v17, v25
      	cnt.16b	v6, v6
      	movi.2d	v18, #0000000000000000
      	udot.4s	v18, v11, v6
      	cnt.16b	v6, v7
      	movi.2d	v7, #0000000000000000
      	udot.4s	v7, v11, v6
      	cnt.16b	v6, v16
      	movi.2d	v16, #0000000000000000
      	udot.4s	v16, v11, v6
      	cnt.16b	v6, v17
      	movi.2d	v17, #0000000000000000
      	udot.4s	v17, v11, v6
      	uadalp.2d	v0, v18
      	uadalp.2d	v2, v7
      	uadalp.2d	v3, v16
      	uadalp.2d	v4, v17
      	add.2d	v1, v1, v12
      	subs	x9, x9, #0x8
      	b.ne	0x5bac <_next_batch+0x73c>
      	add.2d	v0, v2, v0
      	add.2d	v1, v4, v3
      	add.2d	v0, v1, v0
      	addp.2d	d0, v0
      	fmov	x8, d0
      	ldr	x9, [sp, #0xa8]
      	cmp	x9, x11
      	b.eq	0x5d24 <_next_batch+0x8b4>
      	mov.d	x10, v5[1]
      	ldr	x13, [sp, #0x8]
      	mov	x9, x11
      	ldr	x11, [sp, #0xa8]
      	sub	x11, x11, x9
      	ldr	x12, [sp, #0xe0]
      	add	x12, x12, x9, lsl #3
      	ldr	x14, [x12], #0x8
      	orr	x10, x10, x14, lsl #1
      	eor	x10, x10, x14
      	sub	x13, x22, x13
      	lsl	x15, x27, x13
      	cmp	x13, #0x40
      	csinv	x13, x27, x15, hs
      	and	x10, x10, x13
      	fmov	d0, x10
      	cnt.8b	v0, v0
      	addv.8b	b0, v0
      	fmov	x10, d0
      	add	x8, x10, x8
      	lsr	x10, x14, #63
      	add	x9, x9, #0x1
      	lsl	x13, x9, #6
      	subs	x11, x11, #0x1
      	b.ne	0x5cdc <_next_batch+0x86c>
      	lsl	x8, x8, #5
      	add	x8, x8, #0x20
      	cmp	x22, x8
      	ldr	x8, [sp, #0xe0]
      	csel	x3, xzr, x8, lo
      	cset	w24, lo
      	sxtw	x27, w16
      	mov	x0, x20
      	mov	x1, x19
      	mov	x2, x25
      	bl	0x730c <_parquet_scan_pass_reader>
      	str	x0, [sp, #0x148]
      	ldr	w8, [x26, #0x2b0]
      	add	w14, w27, #0x1
      	cmp	w8, w14
      	csinc	w8, w8, w27, gt
      	sub	w9, w8, #0x1
      	str	x27, [sp, #0xc8]
      	cmp	w27, w9
      	add	x13, sp, #0x268
      	str	x25, [sp, #0xb8]
      	b.eq	0x5da8 <_next_batch+0x938>
      	ldr	x9, [x26, #0x2a8]
      	ldr	x10, [x26, #0x2b8]
      	ldrsw	x11, [x10, w14, sxtw #2]
      	mov	w12, #0x58              ; =88
      	smaddl	x11, w11, w12, x9
      	ldr	w11, [x11, #0x18]
      	cmp	w11, w19
      	b.ne	0x5db8 <_next_batch+0x948>
      	add	w14, w14, #0x1
      	cmp	w8, w14
      	b.ne	0x5d84 <_next_batch+0x914>
      	sxtw	x9, w8
      	str	x9, [sp, #0x138]
      	str	x8, [sp, #0xc0]
      	b	0x5dc8 <_next_batch+0x958>
      	str	x14, [sp, #0xc0]
      	mov	x8, x14
      	sxtw	x8, w8
      	str	x8, [sp, #0x138]
      	mov	w25, #0x0               ; =0
      	mov	x27, #0x0               ; =0
      	mov	x20, x22
      	b	0x5df4 <_next_batch+0x984>
      	mov	w25, #0x1               ; =1
      	ldr	x20, [sp, #0xe8]
      	ldr	x27, [sp, #0xf8]
      	add	x27, x27, #0x400
      	ldr	x22, [sp, #0xd0]
      	cmp	x27, x22
      	b.hs	0x5ad0 <_next_batch+0x660>
      	subs	x8, x20, #0x400
      	str	x8, [sp, #0xe8]
      	mov	w9, #0x400              ; =1024
      	str	x20, [sp, #0x130]
      	csel	x8, x20, x9, lo
      	add	x8, x8, #0x3f
      	lsr	x10, x8, #6
      	cmp	x10, #0x1
      	csinc	x28, x10, xzr, hi
      	sub	x8, x22, x27
      	cmp	x8, #0x400
      	csel	x19, x8, x9, lo
      	adrp	x8, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x8, [x8, #0xa30]
      	ldr	w8, [x8]
      	cbnz	w8, 0x60f0 <_next_batch+0xc80>
      	mov	x8, #0x0                ; =0
      	mov	x26, #0x0               ; =0
      	lsr	x14, x27, #3
      	neg	x9, x28
      	str	x9, [sp, #0x120]
      	and	x9, x10, #0x38
      	stp	x9, x10, [sp, #0x108]
      	ldp	x9, x10, [sp, #0xd8]
      	add	x9, x9, x14
      	stp	x27, x9, [sp, #0xf8]
      	lsl	x9, x28, #3
      	add	x27, x10, x14
      	add	x20, x27, x9
      	add	x16, x23, x9
      	add	x9, x19, #0x3f
      	lsr	x22, x9, #6
      	and	x9, x19, #0x3f
      	mov	x10, #-0x1              ; =-1
      	lsl	x10, x10, x19
      	mvn	x10, x10
      	b	0x5eb4 <_next_batch+0xa44>
      	ldr	x11, [x27, x8, lsl #3]
      	mov	x12, x11
      	str	x12, [x13, x8, lsl #3]
      	fmov	d0, x11
      	cnt.8b	v0, v0
      	addv.8b	b0, v0
      	fmov	x11, d0
      	add	x26, x11, x26
      	add	x8, x8, #0x1
      	cmp	x28, x8
      	b.eq	0x5ed0 <_next_batch+0xa60>
      	cbz	w24, 0x5e88 <_next_batch+0xa18>
      	cmp	x9, #0x0
      	add	x11, x8, #0x1
      	ccmp	x11, x22, #0x0, ne
      	csinv	x12, x10, xzr, hs
      	ldr	x11, [x27, x8, lsl #3]
      	b	0x5e90 <_next_batch+0xa20>
      	cbz	x26, 0x5ddc <_next_batch+0x96c>
      	str	x16, [sp, #0x128]
      	mov	x28, x14
      	add	x8, sp, #0x1e0
      	movi.2d	v0, #0000000000000000
      	stp	q0, q0, [x8, #0x60]
      	stp	q0, q0, [x8, #0x40]
      	stp	q0, q0, [x8, #0x20]
      	stp	q0, q0, [x8]
      	add	x8, sp, #0x2e8
      	str	x8, [sp]
      	add	x3, sp, #0x268
      	add	x5, sp, #0x1e0
      	add	x7, sp, #0x158
      	ldr	x0, [sp, #0x148]
      	ldr	x1, [sp, #0xf8]
      	mov	x2, x19
      	mov	x4, x22
      	mov	x6, x22
      	bl	0x1bae8 <_tess_parquet_read>
      	tbz	w0, #0x0, 0x64c4 <_next_batch+0x1054>
      	ldr	x8, [sp, #0x158]
      	cmp	w24, #0x0
      	csel	x9, x19, x26, ne
      	cmp	x8, x9
      	b.ne	0x64cc <_next_batch+0x105c>
      	ldp	x8, x9, [sp, #0xc0]
      	cmp	w9, w8
      	add	x13, sp, #0x268
      	b.ge	0x60c4 <_next_batch+0xc54>
      	ldr	x8, [sp, #0x128]
      	cmp	x27, x8
      	ccmp	x23, x20, #0x2, lo
      	cset	w8, lo
      	str	w8, [sp, #0x128]
      	ldr	x8, [sp, #0x110]
      	and	x26, x8, #0x38
      	ldr	x8, [sp, #0xe0]
      	add	x8, x8, x28
      	str	x8, [sp, #0x118]
      	ldr	x28, [sp, #0xc8]
      	b	0x5f88 <_next_batch+0xb18>
      	add	x28, x28, #0x1
      	ldr	x8, [sp, #0x138]
      	cmp	x28, x8
      	b.eq	0x60c4 <_next_batch+0xc54>
      	ldp	x9, x0, [sp, #0x140]
      	ldr	x8, [x9, #0x2a8]
      	ldr	x9, [x9, #0x2b8]
      	ldrsw	x9, [x9, x28, lsl #2]
      	mov	w10, #0x58              ; =88
      	smaddl	x8, w9, w10, x8
      	ldr	x1, [x8, #0x50]
      	add	x2, sp, #0x160
      	add	x4, sp, #0x2e8
      	mov	x3, x22
      	bl	0x1e43c <_tess_parquet_window_test>
      	tbz	w0, #0x0, 0x64c4 <_next_batch+0x1054>
      	ldr	x8, [sp, #0x158]
      	cmp	x8, x19
      	b.ne	0x5fe8 <_next_batch+0xb78>
      	ldr	x8, [sp, #0x130]
      	cmp	x8, #0x1c1
      	cset	w8, lo
      	ldr	w9, [sp, #0x128]
      	orr	w8, w8, w9
      	add	x13, sp, #0x268
      	tbz	w8, #0x0, 0x6048 <_next_batch+0xbd8>
      	mov	x9, #0x0                ; =0
      	b	0x6090 <_next_batch+0xc20>
      	mov	x8, #0x0                ; =0
      	mov	x9, #0x0                ; =0
      	add	x13, sp, #0x268
      	b	0x6004 <_next_batch+0xb94>
      	add	x8, x8, #0x1
      	cmp	x8, x22
      	b.eq	0x5f78 <_next_batch+0xb08>
      	ldr	x10, [x21, x8, lsl #3]
      	cbnz	x10, 0x6020 <_next_batch+0xbb0>
      	b	0x5ff8 <_next_batch+0xb88>
      	add	x9, x9, #0x1
      	sub	x11, x10, #0x1
      	ands	x10, x11, x10
      	b.eq	0x5ff8 <_next_batch+0xb88>
      	lsr	x11, x9, #6
      	ldr	x11, [x23, x11, lsl #3]
      	lsr	x11, x11, x9
      	tbnz	w11, #0x0, 0x6010 <_next_batch+0xba0>
      	neg	x11, x10
      	and	x11, x10, x11
      	ldr	x12, [x27, x8, lsl #3]
      	bic	x11, x12, x11
      	str	x11, [x27, x8, lsl #3]
      	b	0x6010 <_next_batch+0xba0>
      	ldp	x8, x10, [sp, #0x100]
      	ldr	x9, [sp, #0xf0]
      	ldp	q0, q1, [x9, #-0x20]
      	ldp	q2, q3, [x9], #0x40
      	ldp	q4, q5, [x8, #-0x20]
      	ldp	q6, q7, [x8]
      	and.16b	v0, v4, v0
      	and.16b	v1, v5, v1
      	and.16b	v2, v6, v2
      	and.16b	v3, v7, v3
      	stp	q0, q1, [x8, #-0x20]
      	stp	q2, q3, [x8], #0x40
      	subs	x10, x10, #0x8
      	b.ne	0x6050 <_next_batch+0xbe0>
      	mov	x9, x26
      	ldr	x8, [sp, #0x110]
      	cmp	x8, x26
      	b.eq	0x5f78 <_next_batch+0xb08>
      	ldr	x8, [sp, #0x120]
      	add	x8, x8, x9
      	lsl	x10, x9, #3
      	ldr	x9, [sp, #0x118]
      	add	x9, x9, x10
      	add	x10, x23, x10
      	ldr	x11, [x10], #0x8
      	ldr	x12, [x9]
      	and	x11, x12, x11
      	str	x11, [x9], #0x8
      	adds	x8, x8, #0x1
      	b.lo	0x60a8 <_next_batch+0xc38>
      	b	0x5f78 <_next_batch+0xb08>
      	tbnz	w25, #0x0, 0x5dd8 <_next_batch+0x968>
      	mov	w8, #0x1                ; =1
      	ldr	x20, [sp, #0xe8]
      	ldr	x9, [x27], #0x8
      	cmp	x9, #0x0
      	cset	w25, ne
      	cmp	x8, x22
      	b.hs	0x5de0 <_next_batch+0x970>
      	add	x8, x8, #0x1
      	cbz	x9, 0x60d0 <_next_batch+0xc60>
      	b	0x5de0 <_next_batch+0x970>
      	mov	x22, x10
      	bl	0x642f98 <_writev+0x642f98>
      	mov	x10, x22
      	add	x13, sp, #0x268
      	b	0x5e34 <_next_batch+0x9c4>
      	mov	x0, x25
      	bl	0x7ecc <_parquet_scan_skip_group>
      	mov	x0, x25
      	bl	0x6f84 <_parquet_scan_group_rows>
      	mov	w19, #0x0               ; =0
      	str	x0, [x26, #0x178]
      	b	0x5798 <_next_batch+0x328>
      	ldrsw	x10, [x26, #0x170]
      	sub	x9, x9, x8
      	cmp	x9, x10
      	csel	x19, x9, x10, lo
      	and	w9, w8, #0x3ff
      	strh	w9, [x26, #0x1e4]
      	add	x8, x8, w19, sxtw
      	str	x8, [x26, #0x178]
      	b	0x5798 <_next_batch+0x328>
      	cbnz	w19, 0x61a4 <_next_batch+0xd34>
      	mov	w19, #0x0               ; =0
      	str	x9, [x26, #0x178]
      	b	0x5798 <_next_batch+0x328>
      	mov	x0, x20
      	ldr	x1, [sp, #0xe0]
      	bl	0x7310 <_parquet_scan_select>
      	tbz	w25, #0x0, 0x6170 <_next_batch+0xd00>
      	mov	w19, #0x0               ; =0
      	ldp	x25, x24, [sp, #0x10]
      	b	0x5798 <_next_batch+0x328>
      	ldr	x25, [sp, #0x10]
      	mov	x0, x25
      	bl	0x6f84 <_parquet_scan_group_rows>
      	mov	w19, #0x0               ; =0
      	str	x0, [x26, #0x178]
      	ldr	x24, [sp, #0x18]
      	b	0x5798 <_next_batch+0x328>
      	bl	0x642f98 <_writev+0x642f98>
      	b	0x57ac <_next_batch+0x33c>
      	mov	x24, #0x0               ; =0
      	mov	w8, #0x1                ; =1
      	strb	w8, [x26, #0x174]
      	b	0x647c <_next_batch+0x100c>
      	ldr	x0, [x26, #0x180]
      	bl	0x642f8c <_writev+0x642f8c>
      	str	xzr, [x26, #0x188]
      	ldr	w8, [x26, #0x280]
      	cmp	w8, #0x1
      	b.lt	0x61f8 <_next_batch+0xd88>
      	mov	x8, #0x0                ; =0
      	mov	x9, #0x0                ; =0
      	ldr	x10, [x26, #0x298]
      	str	xzr, [x10, x9, lsl #3]
      	ldr	x10, [x26, #0x2a0]
      	add	x10, x10, x8
      	str	xzr, [x10, #0x30]
      	ldr	x10, [x26, #0x2a0]
      	add	x10, x10, x8
      	str	xzr, [x10, #0x28]
      	add	x9, x9, #0x1
      	ldrsw	x10, [x26, #0x280]
      	add	x8, x8, #0x38
      	cmp	x9, x10
      	b.lt	0x61c4 <_next_batch+0xd54>
      	ldr	x10, [sp, #0xa0]
      	str	x10, [x26, #0x1d8]
      	ldrh	w8, [x26, #0x1e4]
      	ldr	x9, [x25, #0x90]
      	cbz	x9, 0x6234 <_next_batch+0xdc4>
      	lsr	x11, x10, #3
      	lsr	x10, x8, #6
      	cmp	w8, #0x40
      	ldr	x16, [sp, #0x38]
      	b.lo	0x6240 <_next_batch+0xdd0>
      	cmp	w8, #0xff
      	b.hi	0x6248 <_next_batch+0xdd8>
      	mov	x12, #0x0               ; =0
      	mov	w13, #0x0               ; =0
      	b	0x63c4 <_next_batch+0xf54>
      	mov	x13, x8
      	ldr	x16, [sp, #0x38]
      	b	0x641c <_next_batch+0xfac>
      	mov	w13, #0x0               ; =0
      	b	0x63ec <_next_batch+0xf7c>
      	cmp	w8, #0x400
      	b.hs	0x625c <_next_batch+0xdec>
      	mov	x12, #0x0               ; =0
      	mov	w13, #0x0               ; =0
      	b	0x6360 <_next_batch+0xef0>
      	and	x12, x10, #0x3f0
      	add	x13, x11, x9
      	add	x13, x13, #0x40
      	movi.2d	v0, #0000000000000000
      	movi.16b	v1, #0x1
      	mov	x14, x12
      	movi.2d	v2, #0000000000000000
      	movi.2d	v3, #0000000000000000
      	movi.2d	v4, #0000000000000000
      	ldp	q5, q6, [x13, #-0x40]
      	ldp	q7, q16, [x13, #-0x20]
      	ldp	q17, q18, [x13]
      	cnt.16b	v6, v6
      	movi.2d	v19, #0000000000000000
      	udot.4s	v19, v1, v6
      	uaddlp.2d	v6, v19
      	cnt.16b	v5, v5
      	movi.2d	v19, #0000000000000000
      	udot.4s	v19, v1, v5
      	uaddlp.2d	v5, v19
      	cnt.16b	v16, v16
      	movi.2d	v19, #0000000000000000
      	ldp	q20, q21, [x13, #0x20]
      	udot.4s	v19, v1, v16
      	uaddlp.2d	v16, v19
      	cnt.16b	v7, v7
      	movi.2d	v19, #0000000000000000
      	udot.4s	v19, v1, v7
      	uaddlp.2d	v7, v19
      	cnt.16b	v18, v18
      	movi.2d	v19, #0000000000000000
      	udot.4s	v19, v1, v18
      	uaddlp.2d	v18, v19
      	cnt.16b	v17, v17
      	movi.2d	v19, #0000000000000000
      	udot.4s	v19, v1, v17
      	uaddlp.2d	v17, v19
      	cnt.16b	v19, v21
      	movi.2d	v21, #0000000000000000
      	udot.4s	v21, v1, v19
      	uaddlp.2d	v19, v21
      	cnt.16b	v20, v20
      	movi.2d	v21, #0000000000000000
      	udot.4s	v21, v1, v20
      	uaddlp.2d	v20, v21
      	uzp1.4s	v5, v5, v6
      	uzp1.4s	v6, v7, v16
      	uzp1.4s	v7, v17, v18
      	uzp1.4s	v16, v20, v19
      	add.4s	v0, v0, v5
      	add.4s	v2, v2, v6
      	add.4s	v3, v3, v7
      	add	x13, x13, #0x80
      	add.4s	v4, v4, v16
      	subs	x14, x14, #0x10
      	b.ne	0x6280 <_next_batch+0xe10>
      	add.4s	v0, v2, v0
      	add.4s	v0, v3, v0
      	add.4s	v0, v4, v0
      	addv.4s	s0, v0
      	fmov	w13, s0
      	cmp	x12, x10
      	b.eq	0x63ec <_next_batch+0xf7c>
      	tst	x10, #0xc
      	b.eq	0x63c4 <_next_batch+0xf54>
      	mov	x14, x12
      	and	x12, x10, #0x3fc
      	movi.2d	v0, #0000000000000000
      	mov.s	v0[0], w13
      	sub	x13, x14, x12
      	add	x14, x11, x14, lsl #3
      	add	x14, x9, x14
      	movi.16b	v1, #0x1
      	ldp	q2, q3, [x14], #0x20
      	cnt.16b	v3, v3
      	movi.2d	v4, #0000000000000000
      	udot.4s	v4, v1, v3
      	uaddlp.2d	v3, v4
      	cnt.16b	v2, v2
      	movi.2d	v4, #0000000000000000
      	udot.4s	v4, v1, v2
      	uaddlp.2d	v2, v4
      	uzp1.4s	v2, v2, v3
      	add.4s	v0, v0, v2
      	adds	x13, x13, #0x4
      	b.ne	0x6380 <_next_batch+0xf10>
      	addv.4s	s0, v0
      	fmov	w13, s0
      	cmp	x12, x10
      	b.eq	0x63ec <_next_batch+0xf7c>
      	sub	x14, x10, x12
      	add	x12, x11, x12, lsl #3
      	add	x12, x9, x12
      	ldr	d0, [x12], #0x8
      	cnt.8b	v0, v0
      	addv.8b	b0, v0
      	fmov	w15, s0
      	add	w13, w13, w15
      	subs	x14, x14, #0x1
      	b.ne	0x63d0 <_next_batch+0xf60>
      	and	x12, x8, #0x3f
      	cbz	w12, 0x641c <_next_batch+0xfac>
      	add	x9, x9, x11
      	ldr	x9, [x9, w10, uxtw #3]
      	mov	x10, #-0x1              ; =-1
      	lsl	x10, x10, x12
      	bic	x9, x9, x10
      	fmov	d0, x9
      	cnt.8b	v0, v0
      	addv.8b	b0, v0
      	fmov	w9, s0
      	add	w13, w13, w9
      	str	w13, [x26, #0x1e0]
      	ldr	x9, [x25, #0x90]
      	cbz	x9, 0x6440 <_next_batch+0xfd0>
      	sub	w9, w19, #0x1
      	ldrh	w10, [x16, w9, sxtw #1]
      	sub	w8, w10, w8
      	cmp	w8, w9
      	cset	w8, eq
      	b	0x6444 <_next_batch+0xfd4>
      	mov	w8, #0x1                ; =1
      	strb	w8, [x26, #0x264]
      	str	w19, [x26, #0x268]
      	mov	x8, #-0x1               ; =-1
      	lsl	x9, x8, x19
      	cmp	w19, #0x40
      	csinv	x8, x8, x9, eq
      	str	x8, [x26, #0x278]
      	str	x8, [x26, #0x270]
      	str	w19, [x26, #0x1a0]
      	ldr	x0, [x26, #0x158]
      	cbz	x0, 0x647c <_next_batch+0x100c>
      	mov	x1, x24
      	bl	0x157c8 <_tess_projection_wrap>
      	mov	x24, x0
      	ldur	x8, [x29, #-0x98]
      	adrp	x9, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x9, [x9, #0xf38]
      	ldr	x9, [x9]
      	cmp	x9, x8
      	b.ne	0x64d0 <_next_batch+0x1060>
      	mov	x0, x24
      	add	sp, sp, #0x410
      	ldp	x29, x30, [sp, #0x80]
      	ldp	x20, x19, [sp, #0x70]
      	ldp	x22, x21, [sp, #0x60]
      	ldp	x24, x23, [sp, #0x50]
      	ldp	x26, x25, [sp, #0x40]
      	ldp	x28, x27, [sp, #0x30]
      	ldp	d9, d8, [sp, #0x20]
      	ldp	d11, d10, [sp, #0x10]
      	ldp	d13, d12, [sp], #0x90
      	ret
      	add	x0, sp, #0x2e8
      	bl	0x62e350 <_parquet_raise>
      	bl	0x62e610 <_next_batch.cold.1>
      	bl	0x6430b8 <_writev+0x6430b8>
