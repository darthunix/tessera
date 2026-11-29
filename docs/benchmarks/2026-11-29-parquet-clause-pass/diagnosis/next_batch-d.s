
d.dylib:	file format mach-o arm64

Disassembly of section __TEXT,__text:

0000000000005470 <_next_batch>:
      	sub	sp, sp, #0x1a0
      	stp	x28, x27, [sp, #0x140]
      	stp	x26, x25, [sp, #0x150]
      	stp	x24, x23, [sp, #0x160]
      	stp	x22, x21, [sp, #0x170]
      	stp	x20, x19, [sp, #0x180]
      	stp	x29, x30, [sp, #0x190]
      	add	x29, sp, #0x190
      	adrp	x8, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x8, [x8, #0xf38]
      	ldr	x8, [x8]
      	stur	x8, [x29, #-0x60]
      	ldrb	w8, [x0, #0x174]
      	tbz	w8, #0x0, 0x54b0 <_next_batch+0x40>
      	mov	x1, #0x0                ; =0
      	b	0x5cd8 <_next_batch+0x868>
      	mov	x20, x0
      	ldr	x21, [x0, #0x110]
      	add	x8, x0, #0x190
      	str	x8, [sp, #0x8]
      	ldrb	w8, [x0, #0x2c0]
      	tbnz	w8, #0x0, 0x5710 <_next_batch+0x2a0>
      	ldr	w8, [x20, #0x2b0]
      	cmp	w8, #0x1
      	b.lt	0x5710 <_next_batch+0x2a0>
      	ldr	x22, [x20, #0x80]
      	ldr	x0, [x20, #0x2c8]
      	bl	0x642fc4 <_writev+0x642fc4>
      	ldr	w8, [x20, #0x2b0]
      	cmp	w8, #0x1
      	b.lt	0x5708 <_next_batch+0x298>
      	mov	x25, #0x0               ; =0
      	adrp	x27, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x27, [x27, #0x9a8]
      	b	0x5544 <_next_batch+0xd4>
      	ldr	w8, [x23, #0x10]
      	sxtw	x9, w24
      	cmp	w8, #0x15
      	sxth	x10, w24
      	csel	x10, x24, x10, ne
      	cmp	w8, #0x17
      	csel	x10, x9, x10, eq
      	cmp	w8, #0x43a
      	csel	x8, x9, x10, eq
      	ldr	x9, [x26]
      	str	x8, [x9]
      	str	x19, [x27]
      	ldr	x0, [x22, #0x28]
      	bl	0x642fc4 <_writev+0x642fc4>
      	add	x25, x25, #0x1
      	ldrsw	x8, [x20, #0x2b0]
      	cmp	x25, x8
      	b.ge	0x5708 <_next_batch+0x298>
      	ldr	x8, [x20, #0x2a8]
      	mov	w9, #0x58               ; =88
      	madd	x23, x25, x9, x8
      	mov	x28, x23
      	str	wzr, [x28, #0x38]!
      	mov	x26, x23
      	str	xzr, [x26, #0x28]!
      	str	xzr, [x23, #0x30]
      	stp	xzr, xzr, [x23, #0x40]
      	ldr	x0, [x23, #0x20]
      	cbz	x0, 0x5534 <_next_batch+0xc4>
      	ldr	x8, [x22, #0x28]
      	ldr	x19, [x27]
      	str	x8, [x27]
      	ldr	x8, [x0, #0x20]
      	add	x2, sp, #0x1f
      	mov	x1, x22
      	blr	x8
      	ldr	x8, [x20, #0x2c8]
      	str	x8, [x27]
      	ldr	w8, [x23, #0x4]
      	cmp	w8, #0x9
      	b.lt	0x55b0 <_next_batch+0x140>
      	ldrb	w8, [sp, #0x1f]
      	tbz	w8, #0x0, 0x568c <_next_batch+0x21c>
      	mov	x24, #0x0               ; =0
      	b	0x5694 <_next_batch+0x224>
      	cmp	w8, #0x6
      	b.ne	0x56d0 <_next_batch+0x260>
      	ldrb	w8, [sp, #0x1f]
      	tbnz	w8, #0x0, 0x5528 <_next_batch+0xb8>
      	bl	0x6439a8 <_writev+0x6439a8>
      	mov	x24, x0
      	ldr	w0, [x23, #0x10]
      	add	x1, sp, #0x1c
      	add	x2, sp, #0x1b
      	add	x3, sp, #0x1a
      	bl	0x643600 <_writev+0x643600>
      	ldr	w1, [x23, #0x10]
      	ldrsh	w2, [sp, #0x1c]
      	ldrb	w3, [sp, #0x1b]
      	ldrsb	w4, [sp, #0x1a]
      	add	x5, sp, #0x20
      	add	x6, sp, #0x10
      	mov	x0, x24
      	mov	x7, x28
      	bl	0x643318 <_writev+0x643318>
      	ldr	w8, [x23, #0x38]
      	cmp	w8, #0x1
      	csinc	w1, w8, wzr, gt
      	mov	w0, #0x8                ; =8
      	bl	0x643978 <_writev+0x643978>
      	str	x0, [x23, #0x28]
      	ldr	x8, [sp, #0x10]
      	str	x8, [x23, #0x30]
      	ldr	w8, [x23, #0x38]
      	cmp	w8, #0x1
      	b.lt	0x5528 <_next_batch+0xb8>
      	mov	x8, #0x0                ; =0
      	b	0x5678 <_next_batch+0x208>
      	ldr	x9, [sp, #0x20]
      	ldr	x9, [x9, x8, lsl #3]
      	ldr	w10, [x23, #0x10]
      	sxtw	x11, w9
      	cmp	w10, #0x15
      	sxth	x12, w9
      	csel	x9, x9, x12, ne
      	cmp	w10, #0x17
      	csel	x9, x11, x9, eq
      	cmp	w10, #0x43a
      	csel	x9, x11, x9, eq
      	ldr	x10, [x26]
      	str	x9, [x10, x8, lsl #3]
      	add	x8, x8, #0x1
      	ldrsw	x9, [x28]
      	cmp	x8, x9
      	b.ge	0x5528 <_next_batch+0xb8>
      	ldr	x9, [sp, #0x10]
      	ldrb	w9, [x9, x8]
      	tbz	w9, #0x0, 0x5634 <_next_batch+0x1c4>
      	mov	x9, #0x0                ; =0
      	b	0x5660 <_next_batch+0x1f0>
      	bl	0x6439b4 <_writev+0x6439b4>
      	mov	x24, x0
      	mov	w8, #0x1                ; =1
      	str	w8, [x23, #0x38]
      	mov	w0, #0x1                ; =1
      	bl	0x643954 <_writev+0x643954>
      	str	x0, [x23, #0x30]
      	ldrb	w8, [sp, #0x1f]
      	strb	w8, [x0]
      	cbz	x24, 0x5528 <_next_batch+0xb8>
      	add	x8, x24, #0x4
      	str	x8, [x23, #0x40]
      	ldr	w8, [x24]
      	lsr	x8, x8, #2
      	sub	x8, x8, #0x4
      	str	x8, [x23, #0x48]
      	b	0x5528 <_next_batch+0xb8>
      	mov	x24, x0
      	mov	w8, #0x1                ; =1
      	str	w8, [x23, #0x38]
      	mov	w0, #0x8                ; =8
      	bl	0x643954 <_writev+0x643954>
      	str	x0, [x23, #0x28]
      	mov	w0, #0x1                ; =1
      	bl	0x643954 <_writev+0x643954>
      	str	x0, [x23, #0x30]
      	ldrb	w8, [sp, #0x1f]
      	strb	w8, [x0]
      	tbz	w8, #0x0, 0x54fc <_next_batch+0x8c>
      	mov	x8, #0x0                ; =0
      	b	0x5520 <_next_batch+0xb0>
      	mov	w8, #0x1                ; =1
      	strb	w8, [x20, #0x2c0]
      	mov	x23, #0x0               ; =0
      	add	x22, x20, #0x1e4
      	adrp	x24, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x24, [x24, #0xa30]
      	mov	x25, #-0x1              ; =-1
      	mov	w26, #0x61b0            ; =25008
      	b	0x5734 <_next_batch+0x2c4>
      	mov	w27, #0x0               ; =0
      	cbnz	w27, 0x5a04 <_next_batch+0x594>
      	ldr	w8, [x24]
      	cbnz	w8, 0x59ec <_next_batch+0x57c>
      	ldrb	w8, [x21, #0xb9]
      	cmp	w8, #0x1
      	b.ne	0x5844 <_next_batch+0x3d4>
      	ldr	x19, [x20, #0x178]
      	mov	x0, x21
      	bl	0x6fec <_parquet_scan_group_rows>
      	cmp	x19, x0
      	b.hs	0x5844 <_next_batch+0x3d4>
      	mov	x0, x21
      	bl	0x6fec <_parquet_scan_group_rows>
      	ldr	x8, [x20, #0x178]
      	and	x23, x8, #0xfffffffffffffc00
      	add	x9, x23, #0x400
      	cmp	x0, x9
      	csel	x9, x0, x9, lo
      	ldr	x10, [x21, #0x90]
      	cbz	x10, 0x59b8 <_next_batch+0x548>
      	cmp	x9, x8
      	b.ls	0x59e0 <_next_batch+0x570>
      	mov	w27, #0x0               ; =0
      	ldr	w10, [x20, #0x170]
      	b	0x579c <_next_batch+0x32c>
      	cmp	x8, x9
      	b.hs	0x59dc <_next_batch+0x56c>
      	cmp	w27, w10
      	b.ge	0x59dc <_next_batch+0x56c>
      	ldr	x11, [x21, #0x90]
      	cbz	x11, 0x57b8 <_next_batch+0x348>
      	lsr	x12, x8, #6
      	ldr	x12, [x11, x12, lsl #3]
      	b	0x57bc <_next_batch+0x34c>
      	mov	x12, #-0x1              ; =-1
      	lsl	x13, x25, x8
      	and	x11, x8, #0xffffffffffffffc0
      	sub	x14, x9, x11
      	lsl	x15, x25, x14
      	cmp	x14, #0x40
      	csinv	x14, x25, x15, hs
      	and	x12, x13, x12
      	ands	x12, x14, x12
      	b.eq	0x5828 <_next_batch+0x3b8>
      	sxtw	x27, w27
      	ldrsw	x10, [x20, #0x170]
      	cmp	x27, x10
      	b.ge	0x5828 <_next_batch+0x3b8>
      	rbit	x10, x12
      	clz	x10, x10
      	orr	x10, x10, x11
      	sub	w13, w10, w23
      	strh	w13, [x22, x27, lsl #1]
      	add	x13, x27, #0x1
      	add	x10, x10, #0x1
      	str	x10, [x20, #0x178]
      	sub	x10, x12, #0x1
      	mov	x27, x13
      	ands	x12, x10, x12
      	b.ne	0x57e4 <_next_batch+0x374>
      	ldr	w10, [x20, #0x170]
      	mov	x27, x13
      	cmp	w27, w10
      	b.ge	0x5794 <_next_batch+0x324>
      	add	x8, x11, #0x40
      	cmp	x8, x9
      	csel	x11, x8, x9, lo
      	str	x11, [x20, #0x178]
      	b	0x5794 <_next_batch+0x324>
      	mov	x0, x21
      	bl	0x7004 <_parquet_scan_next_group>
      	tbz	w0, #0x0, 0x59f4 <_next_batch+0x584>
      	str	xzr, [x20, #0x178]
      	ldr	w8, [x21, #0x28]
      	cmp	w8, #0x1
      	b.lt	0x58a8 <_next_batch+0x438>
      	mov	x8, #0x0                ; =0
      	mov	x9, #0x0                ; =0
      	ldr	x10, [x20, #0x120]
      	str	x25, [x10, x8]
      	ldr	x10, [x20, #0x120]
      	add	x10, x10, x8
      	str	x25, [x10, #0x8]
      	ldr	x10, [x20, #0x120]
      	add	x10, x10, x8
      	str	xzr, [x10, #0x61a0]
      	ldr	x10, [x20, #0x120]
      	add	x10, x10, x8
      	str	xzr, [x10, #0x61a8]
      	add	x9, x9, #0x1
      	ldrsw	x10, [x21, #0x28]
      	add	x8, x8, x26
      	cmp	x9, x10
      	b.lt	0x5868 <_next_batch+0x3f8>
      	ldr	w8, [x20, #0x2b0]
      	cmp	w8, #0x0
      	b.le	0x572c <_next_batch+0x2bc>
      	ldr	x19, [x20, #0x110]
      	mov	x0, x20
      	bl	0x653c <_make_tests>
      	ldr	w8, [x20, #0x2b0]
      	cmp	w8, #0x1
      	b.lt	0x572c <_next_batch+0x2bc>
      	mov	x27, #0x0               ; =0
      	mov	x28, #0x0               ; =0
      	ldr	x8, [x20, #0x2a8]
      	ldp	x9, x10, [x19, #0x58]
      	ldr	x0, [x9, #0x8]
      	add	x8, x8, x27
      	ldrsw	x9, [x8, #0x18]
      	ldr	x1, [x10, x9, lsl #3]
      	ldr	x2, [x19, #0x78]
      	ldr	x3, [x8, #0x50]
      	add	x5, sp, #0x10
      	add	x6, sp, #0x20
      	mov	w4, #0x0                ; =0
      	bl	0x1b1a4 <_tess_parquet_group_ruled_out>
      	tbz	w0, #0x0, 0x5d14 <_next_batch+0x8a4>
      	ldrb	w8, [sp, #0x10]
      	tbnz	w8, #0x0, 0x599c <_next_batch+0x52c>
      	add	x28, x28, #0x1
      	ldrsw	x8, [x20, #0x2b0]
      	add	x27, x27, #0x58
      	cmp	x28, x8
      	b.lt	0x58d4 <_next_batch+0x464>
      	cmp	w8, #0x1
      	b.lt	0x572c <_next_batch+0x2bc>
      	mov	x27, #0x0               ; =0
      	mov	x28, #0x0               ; =0
      	ldr	x8, [x20, #0x2a8]
      	ldp	x9, x10, [x19, #0x58]
      	ldr	x0, [x9, #0x8]
      	add	x8, x8, x27
      	ldrsw	x9, [x8, #0x18]
      	ldr	x1, [x10, x9, lsl #3]
      	ldr	x2, [x19, #0x78]
      	ldr	x3, [x8, #0x50]
      	add	x5, sp, #0x10
      	add	x6, sp, #0x20
      	mov	w4, #0x1                ; =1
      	bl	0x1b1a4 <_tess_parquet_group_ruled_out>
      	cbz	w0, 0x5d14 <_next_batch+0x8a4>
      	ldrb	w8, [sp, #0x10]
      	tbnz	w8, #0x0, 0x599c <_next_batch+0x52c>
      	add	x28, x28, #0x1
      	ldrsw	x8, [x20, #0x2b0]
      	add	x27, x27, #0x58
      	cmp	x28, x8
      	b.lt	0x5934 <_next_batch+0x4c4>
      	cmp	w8, #0x1
      	b.lt	0x572c <_next_batch+0x2bc>
      	mov	x0, x20
      	bl	0x5d20 <_select_rows>
      	tbnz	w0, #0x0, 0x572c <_next_batch+0x2bc>
      	b	0x59a4 <_next_batch+0x534>
      	mov	x0, x21
      	bl	0x7f34 <_parquet_scan_skip_group>
      	mov	x0, x21
      	bl	0x6fec <_parquet_scan_group_rows>
      	mov	w27, #0x0               ; =0
      	str	x0, [x20, #0x178]
      	b	0x5730 <_next_batch+0x2c0>
      	ldrsw	x10, [x20, #0x170]
      	sub	x9, x9, x8
      	cmp	x9, x10
      	csel	x27, x9, x10, lo
      	and	w9, w8, #0x3ff
      	strh	w9, [x20, #0x1e4]
      	add	x8, x8, w27, sxtw
      	str	x8, [x20, #0x178]
      	b	0x5730 <_next_batch+0x2c0>
      	cbnz	w27, 0x5a04 <_next_batch+0x594>
      	mov	w27, #0x0               ; =0
      	str	x9, [x20, #0x178]
      	b	0x5730 <_next_batch+0x2c0>
      	bl	0x642fd0 <_writev+0x642fd0>
      	b	0x573c <_next_batch+0x2cc>
      	mov	x1, #0x0                ; =0
      	mov	w8, #0x1                ; =1
      	strb	w8, [x20, #0x174]
      	b	0x5cd8 <_next_batch+0x868>
      	ldr	x0, [x20, #0x180]
      	bl	0x642fc4 <_writev+0x642fc4>
      	str	xzr, [x20, #0x188]
      	ldr	w8, [x20, #0x280]
      	cmp	w8, #0x1
      	b.lt	0x5a58 <_next_batch+0x5e8>
      	mov	x8, #0x0                ; =0
      	mov	x9, #0x0                ; =0
      	ldr	x10, [x20, #0x298]
      	str	xzr, [x10, x9, lsl #3]
      	ldr	x10, [x20, #0x2a0]
      	add	x10, x10, x8
      	str	xzr, [x10, #0x30]
      	ldr	x10, [x20, #0x2a0]
      	add	x10, x10, x8
      	str	xzr, [x10, #0x28]
      	add	x9, x9, #0x1
      	ldrsw	x10, [x20, #0x280]
      	add	x8, x8, #0x38
      	cmp	x9, x10
      	b.lt	0x5a24 <_next_batch+0x5b4>
      	str	x23, [x20, #0x1d8]
      	ldrh	w8, [x20, #0x1e4]
      	ldr	x9, [x21, #0x90]
      	cbz	x9, 0x5a90 <_next_batch+0x620>
      	lsr	x11, x23, #3
      	lsr	x10, x8, #6
      	cmp	w8, #0x40
      	b.lo	0x5a9c <_next_batch+0x62c>
      	cmp	w8, #0xff
      	ldr	x1, [sp, #0x8]
      	b.hi	0x5aa8 <_next_batch+0x638>
      	mov	x12, #0x0               ; =0
      	mov	w13, #0x0               ; =0
      	b	0x5c24 <_next_batch+0x7b4>
      	mov	x13, x8
      	ldr	x1, [sp, #0x8]
      	b	0x5c7c <_next_batch+0x80c>
      	mov	w13, #0x0               ; =0
      	ldr	x1, [sp, #0x8]
      	b	0x5c4c <_next_batch+0x7dc>
      	cmp	w8, #0x400
      	b.hs	0x5abc <_next_batch+0x64c>
      	mov	x12, #0x0               ; =0
      	mov	w13, #0x0               ; =0
      	b	0x5bc0 <_next_batch+0x750>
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
      	b.ne	0x5ae0 <_next_batch+0x670>
      	add.4s	v0, v2, v0
      	add.4s	v0, v3, v0
      	add.4s	v0, v4, v0
      	addv.4s	s0, v0
      	fmov	w13, s0
      	cmp	x12, x10
      	b.eq	0x5c4c <_next_batch+0x7dc>
      	tst	x10, #0xc
      	b.eq	0x5c24 <_next_batch+0x7b4>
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
      	b.ne	0x5be0 <_next_batch+0x770>
      	addv.4s	s0, v0
      	fmov	w13, s0
      	cmp	x12, x10
      	b.eq	0x5c4c <_next_batch+0x7dc>
      	sub	x14, x10, x12
      	add	x12, x11, x12, lsl #3
      	add	x12, x9, x12
      	ldr	d0, [x12], #0x8
      	cnt.8b	v0, v0
      	addv.8b	b0, v0
      	fmov	w15, s0
      	add	w13, w13, w15
      	subs	x14, x14, #0x1
      	b.ne	0x5c30 <_next_batch+0x7c0>
      	and	x12, x8, #0x3f
      	cbz	w12, 0x5c7c <_next_batch+0x80c>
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
      	str	w13, [x20, #0x1e0]
      	ldr	x9, [x21, #0x90]
      	cbz	x9, 0x5ca0 <_next_batch+0x830>
      	sub	w9, w27, #0x1
      	ldrh	w10, [x22, w9, sxtw #1]
      	sub	w8, w10, w8
      	cmp	w8, w9
      	cset	w8, eq
      	b	0x5ca4 <_next_batch+0x834>
      	mov	w8, #0x1                ; =1
      	strb	w8, [x20, #0x264]
      	str	w27, [x20, #0x268]
      	mov	x8, #-0x1               ; =-1
      	lsl	x9, x8, x27
      	cmp	w27, #0x40
      	csinv	x8, x8, x9, eq
      	str	x8, [x20, #0x278]
      	str	x8, [x20, #0x270]
      	str	w27, [x20, #0x1a0]
      	ldr	x0, [x20, #0x158]
      	cbz	x0, 0x5cd8 <_next_batch+0x868>
      	bl	0x15830 <_tess_projection_wrap>
      	mov	x1, x0
      	ldur	x8, [x29, #-0x60]
      	adrp	x9, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x9, [x9, #0xf38]
      	ldr	x9, [x9]
      	cmp	x9, x8
      	b.ne	0x5d1c <_next_batch+0x8ac>
      	mov	x0, x1
      	ldp	x29, x30, [sp, #0x190]
      	ldp	x20, x19, [sp, #0x180]
      	ldp	x22, x21, [sp, #0x170]
      	ldp	x24, x23, [sp, #0x160]
      	ldp	x26, x25, [sp, #0x150]
      	ldp	x28, x27, [sp, #0x140]
      	add	sp, sp, #0x1a0
      	ret
      	add	x0, sp, #0x20
      	bl	0x62e3b8 <_parquet_raise>
      	bl	0x6430f0 <_writev+0x6430f0>
