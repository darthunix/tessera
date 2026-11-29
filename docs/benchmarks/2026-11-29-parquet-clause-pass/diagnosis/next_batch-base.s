
base.dylib:	file format mach-o arm64

Disassembly of section __TEXT,__text:

0000000000005470 <_next_batch>:
      	stp	x28, x27, [sp, #-0x60]!
      	stp	x26, x25, [sp, #0x10]
      	stp	x24, x23, [sp, #0x20]
      	stp	x22, x21, [sp, #0x30]
      	stp	x20, x19, [sp, #0x40]
      	stp	x29, x30, [sp, #0x50]
      	add	x29, sp, #0x50
      	sub	sp, sp, #0x3d0
      	adrp	x8, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x8, [x8, #0xf38]
      	ldr	x8, [x8]
      	stur	x8, [x29, #-0x68]
      	ldrb	w8, [x0, #0x174]
      	tbz	w8, #0x0, 0x54b0 <_next_batch+0x40>
      	mov	x23, #0x0               ; =0
      	b	0x63d4 <_next_batch+0xf64>
      	mov	x20, x0
      	ldr	x24, [x0, #0x110]
      	add	x23, x0, #0x190
      	ldrb	w8, [x0, #0x2c0]
      	tbnz	w8, #0x0, 0x5720 <_next_batch+0x2b0>
      	ldr	w8, [x20, #0x2b0]
      	cmp	w8, #0x1
      	b.lt	0x5720 <_next_batch+0x2b0>
      	stp	x24, x23, [sp, #0x8]
      	ldr	x19, [x20, #0x80]
      	ldr	x0, [x20, #0x2c8]
      	bl	0x642edc <_writev+0x642edc>
      	ldr	w8, [x20, #0x2b0]
      	cmp	w8, #0x1
      	b.lt	0x5714 <_next_batch+0x2a4>
      	mov	x21, #0x0               ; =0
      	mov	w24, #0x58              ; =88
      	adrp	x25, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x25, [x25, #0x9a8]
      	mov	w23, #0x1               ; =1
      	b	0x5524 <_next_batch+0xb4>
      	mov	w23, #0x1               ; =1
      	str	x27, [x25]
      	ldr	x0, [x19, #0x28]
      	bl	0x642edc <_writev+0x642edc>
      	add	x21, x21, #0x1
      	ldrsw	x8, [x20, #0x2b0]
      	cmp	x21, x8
      	b.ge	0x5714 <_next_batch+0x2a4>
      	ldr	x8, [x20, #0x2a8]
      	madd	x28, x21, x24, x8
      	mov	x22, x28
      	str	wzr, [x22, #0x38]!
      	mov	x26, x28
      	str	xzr, [x26, #0x28]!
      	str	xzr, [x28, #0x30]
      	stp	xzr, xzr, [x28, #0x40]
      	ldr	x0, [x28, #0x20]
      	cbz	x0, 0x5514 <_next_batch+0xa4>
      	ldr	x8, [x19, #0x28]
      	ldr	x27, [x25]
      	str	x8, [x25]
      	ldr	x8, [x0, #0x20]
      	add	x2, sp, #0x120
      	mov	x1, x19
      	blr	x8
      	ldr	x8, [x20, #0x2c8]
      	str	x8, [x25]
      	ldr	w8, [x28, #0x4]
      	cmp	w8, #0x9
      	b.lt	0x558c <_next_batch+0x11c>
      	ldrb	w8, [sp, #0x120]
      	tbz	w8, #0x0, 0x5670 <_next_batch+0x200>
      	mov	x22, #0x0               ; =0
      	b	0x5678 <_next_batch+0x208>
      	cmp	w8, #0x6
      	b.ne	0x56b0 <_next_batch+0x240>
      	ldrb	w8, [sp, #0x120]
      	tbnz	w8, #0x0, 0x5508 <_next_batch+0x98>
      	bl	0x6438c0 <_writev+0x6438c0>
      	mov	x23, x0
      	ldr	w0, [x28, #0x10]
      	add	x1, sp, #0x1a0
      	add	x2, sp, #0x118
      	add	x3, sp, #0x117
      	bl	0x643518 <_writev+0x643518>
      	ldr	w1, [x28, #0x10]
      	add	x8, sp, #0x1a0
      	ldrsh	w2, [x8]
      	ldrb	w3, [sp, #0x118]
      	ldrsb	w4, [sp, #0x117]
      	add	x5, sp, #0x2a8
      	add	x6, sp, #0x228
      	mov	x0, x23
      	add	x23, sp, #0x1a0
      	mov	x7, x22
      	bl	0x643230 <_writev+0x643230>
      	ldr	w8, [x28, #0x38]
      	cmp	w8, #0x1
      	csinc	w1, w8, wzr, gt
      	mov	w0, #0x8                ; =8
      	bl	0x643890 <_writev+0x643890>
      	str	x0, [x28, #0x28]
      	ldr	x8, [x23, #0x88]
      	str	x8, [x28, #0x30]
      	ldr	w8, [x28, #0x38]
      	cmp	w8, #0x1
      	b.lt	0x5504 <_next_batch+0x94>
      	mov	x8, #0x0                ; =0
      	b	0x565c <_next_batch+0x1ec>
      	ldr	x9, [x23, #0x108]
      	ldr	x9, [x9, x8, lsl #3]
      	ldr	w10, [x28, #0x10]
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
      	ldrsw	x9, [x22]
      	cmp	x8, x9
      	b.ge	0x5504 <_next_batch+0x94>
      	ldr	x9, [x23, #0x88]
      	ldrb	w9, [x9, x8]
      	tbz	w9, #0x0, 0x5618 <_next_batch+0x1a8>
      	mov	x9, #0x0                ; =0
      	b	0x5644 <_next_batch+0x1d4>
      	bl	0x6438cc <_writev+0x6438cc>
      	mov	x22, x0
      	str	w23, [x28, #0x38]
      	mov	w0, #0x1                ; =1
      	bl	0x64386c <_writev+0x64386c>
      	str	x0, [x28, #0x30]
      	ldrb	w8, [sp, #0x120]
      	strb	w8, [x0]
      	cbz	x22, 0x5508 <_next_batch+0x98>
      	add	x8, x22, #0x4
      	str	x8, [x28, #0x40]
      	ldr	w8, [x22]
      	lsr	x8, x8, #2
      	sub	x8, x8, #0x4
      	str	x8, [x28, #0x48]
      	b	0x5508 <_next_batch+0x98>
      	mov	x22, x0
      	str	w23, [x28, #0x38]
      	mov	w0, #0x8                ; =8
      	bl	0x64386c <_writev+0x64386c>
      	str	x0, [x28, #0x28]
      	mov	w0, #0x1                ; =1
      	bl	0x64386c <_writev+0x64386c>
      	str	x0, [x28, #0x30]
      	ldrb	w8, [sp, #0x120]
      	strb	w8, [x0]
      	tbz	w8, #0x0, 0x56e4 <_next_batch+0x274>
      	mov	x8, #0x0                ; =0
      	b	0x5708 <_next_batch+0x298>
      	ldr	w8, [x28, #0x10]
      	sxtw	x9, w22
      	cmp	w8, #0x15
      	sxth	x10, w22
      	csel	x10, x22, x10, ne
      	cmp	w8, #0x17
      	csel	x10, x9, x10, eq
      	cmp	w8, #0x43a
      	csel	x8, x9, x10, eq
      	ldr	x9, [x26]
      	str	x8, [x9]
      	b	0x5508 <_next_batch+0x98>
      	mov	w8, #0x1                ; =1
      	strb	w8, [x20, #0x2c0]
      	ldp	x24, x23, [sp, #0x8]
      	add	x8, x20, #0x1e4
      	str	x8, [sp, #0x18]
      	add	x8, sp, #0x120
      	add	x8, x8, #0x20
      	stp	x8, xzr, [sp, #0x30]
      	add	x8, sp, #0x228
      	add	x8, x8, #0x20
      	str	x8, [sp, #0xc0]
      	adrp	x25, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x25, [x25, #0xa30]
      	mov	x26, #-0x1              ; =-1
      	mov	w21, #0x61b0            ; =25008
      	mov	w8, #0x3                ; =3
      	dup.2d	v0, x8
      	mov	w8, #0x5                ; =5
      	dup.2d	v1, x8
      	adrp	x8, 0x660000 <_anon.da49bfc92e51405ca87292a2829dbad2.0+0x28df>
      	ldr	q2, [x8, #0xec0]
      	str	q2, [sp, #0x20]
      	mov	w8, #0x7                ; =7
      	dup.2d	v2, x8
      	stp	q1, q0, [sp, #0x60]
      	str	q2, [sp, #0x50]
      	b	0x5788 <_next_batch+0x318>
      	mov	w19, #0x0               ; =0
      	cbnz	w19, 0x60fc <_next_batch+0xc8c>
      	ldr	w8, [x25]
      	cbnz	w8, 0x60e4 <_next_batch+0xc74>
      	ldrb	w8, [x24, #0xb9]
      	cmp	w8, #0x1
      	b.ne	0x58a0 <_next_batch+0x430>
      	ldr	x19, [x20, #0x178]
      	mov	x0, x24
      	bl	0x6ed0 <_parquet_scan_group_rows>
      	cmp	x19, x0
      	b.hs	0x58a0 <_next_batch+0x430>
      	mov	x0, x24
      	bl	0x6ed0 <_parquet_scan_group_rows>
      	ldr	x8, [x20, #0x178]
      	and	x17, x8, #0xfffffffffffffc00
      	add	x9, x17, #0x400
      	cmp	x0, x9
      	csel	x9, x0, x9, lo
      	ldr	x10, [x24, #0x90]
      	str	x17, [sp, #0x38]
      	cbz	x10, 0x6058 <_next_batch+0xbe8>
      	cmp	x9, x8
      	b.ls	0x6080 <_next_batch+0xc10>
      	mov	w19, #0x0               ; =0
      	ldr	w10, [x20, #0x170]
      	ldr	x16, [sp, #0x18]
      	b	0x57f8 <_next_batch+0x388>
      	cmp	x8, x9
      	b.hs	0x607c <_next_batch+0xc0c>
      	cmp	w19, w10
      	b.ge	0x607c <_next_batch+0xc0c>
      	ldr	x11, [x24, #0x90]
      	cbz	x11, 0x5814 <_next_batch+0x3a4>
      	lsr	x12, x8, #6
      	ldr	x12, [x11, x12, lsl #3]
      	b	0x5818 <_next_batch+0x3a8>
      	mov	x12, #-0x1              ; =-1
      	lsl	x13, x26, x8
      	and	x11, x8, #0xffffffffffffffc0
      	sub	x14, x9, x11
      	lsl	x15, x26, x14
      	cmp	x14, #0x40
      	csinv	x14, x26, x15, hs
      	and	x12, x13, x12
      	ands	x12, x14, x12
      	b.eq	0x5884 <_next_batch+0x414>
      	sxtw	x19, w19
      	ldrsw	x10, [x20, #0x170]
      	cmp	x19, x10
      	b.ge	0x5884 <_next_batch+0x414>
      	rbit	x10, x12
      	clz	x10, x10
      	orr	x10, x10, x11
      	sub	w13, w10, w17
      	strh	w13, [x16, x19, lsl #1]
      	add	x13, x19, #0x1
      	add	x10, x10, #0x1
      	str	x10, [x20, #0x178]
      	sub	x10, x12, #0x1
      	mov	x19, x13
      	ands	x12, x10, x12
      	b.ne	0x5840 <_next_batch+0x3d0>
      	ldr	w10, [x20, #0x170]
      	mov	x19, x13
      	cmp	w19, w10
      	b.ge	0x57f0 <_next_batch+0x380>
      	add	x8, x11, #0x40
      	cmp	x8, x9
      	csel	x11, x8, x9, lo
      	str	x11, [x20, #0x178]
      	b	0x57f0 <_next_batch+0x380>
      	mov	x0, x24
      	bl	0x6ee8 <_parquet_scan_next_group>
      	tbz	w0, #0x0, 0x60ec <_next_batch+0xc7c>
      	str	xzr, [x20, #0x178]
      	ldr	w8, [x24, #0x28]
      	cmp	w8, #0x1
      	b.lt	0x5904 <_next_batch+0x494>
      	mov	x8, #0x0                ; =0
      	mov	x9, #0x0                ; =0
      	ldr	x10, [x20, #0x120]
      	str	x26, [x10, x8]
      	ldr	x10, [x20, #0x120]
      	add	x10, x10, x8
      	str	x26, [x10, #0x8]
      	ldr	x10, [x20, #0x120]
      	add	x10, x10, x8
      	str	xzr, [x10, #0x61a0]
      	ldr	x10, [x20, #0x120]
      	add	x10, x10, x8
      	str	xzr, [x10, #0x61a8]
      	add	x9, x9, #0x1
      	ldrsw	x10, [x24, #0x28]
      	add	x8, x8, x21
      	cmp	x9, x10
      	b.lt	0x58c4 <_next_batch+0x454>
      	ldr	w8, [x20, #0x2b0]
      	cmp	w8, #0x0
      	b.le	0x5780 <_next_batch+0x310>
      	ldr	x19, [x20, #0x110]
      	mov	x0, x20
      	bl	0x6420 <_make_tests>
      	ldr	w8, [x20, #0x2b0]
      	cmp	w8, #0x1
      	b.lt	0x5780 <_next_batch+0x310>
      	mov	x21, #0x0               ; =0
      	mov	x22, #0x0               ; =0
      	ldr	x8, [x20, #0x2a8]
      	ldp	x9, x10, [x19, #0x58]
      	ldr	x0, [x9, #0x8]
      	add	x8, x8, x21
      	ldrsw	x9, [x8, #0x18]
      	ldr	x1, [x10, x9, lsl #3]
      	ldr	x2, [x19, #0x78]
      	ldr	x3, [x8, #0x50]
      	add	x5, sp, #0x228
      	add	x6, sp, #0x2a8
      	mov	w4, #0x0                ; =0
      	bl	0x1b08c <_tess_parquet_group_ruled_out>
      	tbz	w0, #0x0, 0x6410 <_next_batch+0xfa0>
      	ldrb	w8, [sp, #0x228]
      	tbnz	w8, #0x0, 0x6038 <_next_batch+0xbc8>
      	add	x22, x22, #0x1
      	ldrsw	x8, [x20, #0x2b0]
      	add	x21, x21, #0x58
      	cmp	x22, x8
      	b.lt	0x5930 <_next_batch+0x4c0>
      	cmp	w8, #0x1
      	mov	w21, #0x61b0            ; =25008
      	b.lt	0x5780 <_next_batch+0x310>
      	mov	x21, #0x0               ; =0
      	mov	x22, #0x0               ; =0
      	ldr	x8, [x20, #0x2a8]
      	ldp	x9, x10, [x19, #0x58]
      	ldr	x0, [x9, #0x8]
      	add	x8, x8, x21
      	ldrsw	x9, [x8, #0x18]
      	ldr	x1, [x10, x9, lsl #3]
      	ldr	x2, [x19, #0x78]
      	ldr	x3, [x8, #0x50]
      	add	x5, sp, #0x228
      	add	x6, sp, #0x2a8
      	mov	w4, #0x1                ; =1
      	bl	0x1b08c <_tess_parquet_group_ruled_out>
      	cbz	w0, 0x6410 <_next_batch+0xfa0>
      	ldrb	w8, [sp, #0x228]
      	tbnz	w8, #0x0, 0x6038 <_next_batch+0xbc8>
      	add	x22, x22, #0x1
      	ldrsw	x8, [x20, #0x2b0]
      	add	x21, x21, #0x58
      	cmp	x22, x8
      	b.lt	0x5994 <_next_batch+0x524>
      	cmp	w8, #0x1
      	mov	w21, #0x61b0            ; =25008
      	b.lt	0x5780 <_next_batch+0x310>
      	stp	x24, x23, [sp, #0x8]
      	ldr	x19, [x20, #0x110]
      	mov	x0, x19
      	bl	0x6ed0 <_parquet_scan_group_rows>
      	mov	x22, x0
      	ldr	x0, [x19, #0x48]
      	adrp	x1, 0x644000 <_writev+0x644000>
      	add	x1, x1, #0xca
      	mov	x2, #0x0                ; =0
      	mov	w3, #0x400              ; =1024
      	mov	w4, #0x2000             ; =8192
      	bl	0x642d50 <_writev+0x642d50>
      	mov	x23, x0
      	ldrsw	x8, [x19, #0x28]
      	lsl	x1, x8, #3
      	bl	0x642eb8 <_writev+0x642eb8>
      	str	x0, [sp, #0x108]
      	ldr	x0, [x19, #0x48]
      	add	x8, x22, #0x3f
      	lsr	x9, x8, #3
      	and	x9, x9, #0x1ffffffffffffff8
      	cmp	x8, #0x7f
      	mov	w8, #0x8                ; =8
      	csel	x1, x9, x8, hi
      	bl	0x642eb8 <_writev+0x642eb8>
      	mov	x27, x0
      	mov	x0, x20
      	bl	0x6420 <_make_tests>
      	cbz	x22, 0x60b4 <_next_batch+0xc44>
      	stp	x23, x19, [sp, #0x98]
      	mov	w24, #0x0               ; =0
      	mov	x15, #0x0               ; =0
      	add	x8, x27, #0x20
      	stp	x8, x22, [sp, #0x40]
      	mov	x21, x22
      	ldp	q18, q17, [sp, #0x60]
      	ldr	q19, [sp, #0x50]
      	str	x27, [sp, #0x88]
      	b	0x5a98 <_next_batch+0x628>
      	add	x15, x15, #0x400
      	cmp	x15, x22
      	b.hs	0x608c <_next_batch+0xc1c>
      	subs	x8, x21, #0x400
      	str	x8, [sp, #0xa8]
      	mov	w9, #0x400              ; =1024
      	csel	x8, x21, x9, lo
      	add	x8, x8, #0x3f
      	lsr	x23, x8, #6
      	cmp	x23, #0x1
      	csinc	x8, x23, xzr, hi
      	str	x8, [sp, #0xb8]
      	sub	x8, x22, x15
      	cmp	x8, #0x400
      	mov	x22, x21
      	csel	x21, x8, x9, lo
      	ldr	w8, [x25]
      	cbnz	w8, 0x6020 <_next_batch+0xbb0>
      	and	x25, x23, #0x38
      	add	x8, x21, #0x3f
      	lsr	x19, x8, #6
      	and	x8, x21, #0x3f
      	lsl	x9, x26, x21
      	mvn	x9, x9
      	str	x22, [sp, #0xd8]
      	cmp	x22, #0x1c1
      	str	x21, [sp, #0xc8]
      	b.hs	0x5b04 <_next_batch+0x694>
      	mov	x10, #0x0               ; =0
      	b	0x5bd4 <_next_batch+0x764>
      	cmp	x8, #0x0
      	cset	w10, eq
      	dup.2s	v0, w10
      	dup.2d	v1, x9
      	and	x10, x23, #0x38
      	dup.2d	v2, x19
      	ldr	x11, [sp, #0x30]
      	mov	x12, x25
      	ldr	q3, [sp, #0x20]
      	mov	w13, #0x1               ; =1
      	mov	w14, #0x8               ; =8
      	dup.2d	v4, x13
      	add.2d	v4, v3, v4
      	add.2d	v5, v3, v17
      	add.2d	v6, v3, v18
      	add.2d	v7, v3, v19
      	cmhi.2d	v4, v2, v4
      	xtn.2s	v4, v4
      	cmhi.2d	v5, v2, v5
      	xtn.2s	v5, v5
      	cmhi.2d	v6, v2, v6
      	xtn.2s	v6, v6
      	cmhi.2d	v7, v2, v7
      	xtn.2s	v7, v7
      	orr.8b	v4, v4, v0
      	ushll.2d	v4, v4, #0x0
      	shl.2d	v4, v4, #0x3f
      	cmlt.2d	v4, v4, #0
      	orr.8b	v5, v5, v0
      	ushll.2d	v5, v5, #0x0
      	shl.2d	v5, v5, #0x3f
      	cmlt.2d	v5, v5, #0
      	orr.8b	v6, v6, v0
      	ushll.2d	v6, v6, #0x0
      	shl.2d	v6, v6, #0x3f
      	cmlt.2d	v6, v6, #0
      	orr.8b	v7, v7, v0
      	ushll.2d	v7, v7, #0x0
      	shl.2d	v7, v7, #0x3f
      	cmlt.2d	v7, v7, #0
      	orr.16b	v4, v4, v1
      	orr.16b	v5, v5, v1
      	orr.16b	v6, v6, v1
      	orr.16b	v7, v7, v1
      	stp	q4, q5, [x11, #-0x20]
      	stp	q6, q7, [x11], #0x40
      	dup.2d	v4, x14
      	add.2d	v3, v3, v4
      	subs	x12, x12, #0x8
      	b.ne	0x5b30 <_next_batch+0x6c0>
      	cmp	x23, x10
      	b.eq	0x5c04 <_next_batch+0x794>
      	add	x11, sp, #0x120
      	add	x11, x11, x10, lsl #3
      	ldr	x12, [sp, #0xb8]
      	sub	x12, x10, x12
      	add	x10, x10, #0x1
      	cmp	x8, #0x0
      	ccmp	x10, x19, #0x0, ne
      	csinv	x13, x9, xzr, hs
      	str	x13, [x11], #0x8
      	add	x10, x10, #0x1
      	adds	x12, x12, #0x1
      	b.lo	0x5be8 <_next_batch+0x778>
      	str	x15, [sp, #0xd0]
      	lsr	x8, x15, #3
      	str	x8, [sp, #0xb0]
      	add	x0, x27, x8
      	lsl	x2, x19, #3
      	add	x1, sp, #0x120
      	str	x0, [sp, #0x90]
      	bl	0x6437b8 <_writev+0x6437b8>
      	ldr	w8, [x20, #0x2b0]
      	cmp	w8, #0x1
      	ldr	x21, [sp, #0xd8]
      	b.lt	0x5ea0 <_next_batch+0xa30>
      	mov	x27, #0x0               ; =0
      	ldp	x11, x9, [sp, #0xb0]
      	neg	x8, x9
      	str	x8, [sp, #0x100]
      	ldr	x8, [sp, #0x40]
      	add	x8, x8, x11
      	str	x8, [sp, #0xf0]
      	lsl	x8, x9, #3
      	ldr	x12, [sp, #0x90]
      	add	x9, x12, x8
      	and	x10, x23, #0x38
      	str	x10, [sp, #0xe8]
      	add	x10, sp, #0x228
      	add	x8, x10, x8
      	cmp	x12, x8
      	ccmp	x10, x9, #0x2, lo
      	cset	w8, lo
      	str	w8, [sp, #0xe4]
      	ldr	x8, [sp, #0x88]
      	add	x8, x8, x11
      	str	x8, [sp, #0xf8]
      	mov	w22, #-0x1              ; =-1
      	b	0x5ca0 <_next_batch+0x830>
      	add	x27, x27, #0x1
      	ldrsw	x8, [x20, #0x2b0]
      	cmp	x27, x8
      	b.ge	0x5ea0 <_next_batch+0xa30>
      	cmp	x21, #0x1c1
      	b.hs	0x5cb4 <_next_batch+0x844>
      	mov	x10, #0x0               ; =0
      	mov	x8, #0x0                ; =0
      	b	0x5d14 <_next_batch+0x8a4>
      	movi.2d	v0, #0000000000000000
      	ldr	x8, [sp, #0xf0]
      	mov	x9, x25
      	movi.2d	v1, #0000000000000000
      	movi.2d	v2, #0000000000000000
      	movi.2d	v3, #0000000000000000
      	ldp	q4, q5, [x8, #-0x20]
      	ldp	q6, q7, [x8], #0x40
      	orr.16b	v0, v4, v0
      	orr.16b	v1, v5, v1
      	orr.16b	v2, v6, v2
      	orr.16b	v3, v7, v3
      	subs	x9, x9, #0x8
      	b.ne	0x5ccc <_next_batch+0x85c>
      	orr.16b	v0, v1, v0
      	orr.16b	v0, v2, v0
      	orr.16b	v0, v3, v0
      	ext.16b	v1, v0, v0, #0x8
      	orr.8b	v0, v0, v1
      	fmov	x8, d0
      	ldr	x9, [sp, #0xe8]
      	mov	x10, x9
      	cmp	x23, x9
      	b.eq	0x5d30 <_next_batch+0x8c0>
      	ldp	x11, x9, [sp, #0xf8]
      	add	x9, x9, x10
      	add	x10, x11, x10, lsl #3
      	ldr	x11, [x10], #0x8
      	orr	x8, x11, x8
      	adds	x9, x9, #0x1
      	b.lo	0x5d20 <_next_batch+0x8b0>
      	cbz	x8, 0x5ea0 <_next_batch+0xa30>
      	mov	x26, x25
      	mov	x25, x23
      	ldr	x8, [x20, #0x2a8]
      	ldr	x9, [x20, #0x2b8]
      	ldrsw	x9, [x9, x27, lsl #2]
      	mov	w10, #0x58              ; =88
      	smaddl	x28, w9, w10, x8
      	ldr	w23, [x28, #0x18]
      	cmp	w22, w23
      	b.eq	0x5dd4 <_next_batch+0x964>
      	ldr	x8, [sp, #0x108]
      	ldr	x0, [x8, w23, sxtw #3]
      	cbnz	x0, 0x5d7c <_next_batch+0x90c>
      	ldp	x2, x0, [sp, #0x98]
      	mov	x1, x23
      	bl	0x7258 <_parquet_scan_every_row_reader>
      	ldr	x8, [sp, #0x108]
      	str	x0, [x8, w23, sxtw #3]
      	add	x8, sp, #0x1a0
      	movi.2d	v0, #0000000000000000
      	stp	q0, q0, [x8, #0x60]
      	stp	q0, q0, [x8, #0x40]
      	stp	q0, q0, [x8, #0x20]
      	stp	q0, q0, [x8]
      	add	x8, sp, #0x2a8
      	str	x8, [sp]
      	add	x3, sp, #0x120
      	add	x5, sp, #0x1a0
      	add	x7, sp, #0x118
      	ldp	x21, x1, [sp, #0xc8]
      	mov	x2, x21
      	mov	x4, x19
      	mov	x6, x19
      	bl	0x1ba38 <_tess_parquet_read>
      	tbz	w0, #0x0, 0x6410 <_next_batch+0xfa0>
      	ldr	x8, [sp, #0x118]
      	mov	x22, x23
      	cmp	x8, x21
      	ldr	x21, [sp, #0xd8]
      	b.ne	0x6418 <_next_batch+0xfa8>
      	ldr	x8, [sp, #0x108]
      	ldr	x0, [x8, w23, sxtw #3]
      	ldr	x1, [x28, #0x50]
      	add	x2, sp, #0x228
      	add	x4, sp, #0x2a8
      	mov	x3, x19
      	bl	0x1e38c <_tess_parquet_window_test>
      	cbz	w0, 0x6410 <_next_batch+0xfa0>
      	cmp	x21, #0x1c1
      	cset	w8, lo
      	ldr	w9, [sp, #0xe4]
      	orr	w8, w8, w9
      	mov	x23, x25
      	tbz	w8, #0x0, 0x5e18 <_next_batch+0x9a8>
      	mov	x9, #0x0                ; =0
      	mov	x25, x26
      	b	0x5e68 <_next_batch+0x9f8>
      	ldr	x8, [sp, #0xf0]
      	ldr	x9, [sp, #0xc0]
      	mov	x25, x26
      	mov	x10, x26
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
      	b.ne	0x5e28 <_next_batch+0x9b8>
      	ldr	x8, [sp, #0xe8]
      	mov	x9, x8
      	cmp	x23, x8
      	b.eq	0x5c90 <_next_batch+0x820>
      	ldr	x8, [sp, #0x100]
      	add	x8, x8, x9
      	lsl	x10, x9, #3
      	ldr	x9, [sp, #0xf8]
      	add	x9, x9, x10
      	add	x11, sp, #0x228
      	add	x10, x11, x10
      	ldr	x11, [x10], #0x8
      	ldr	x12, [x9]
      	and	x11, x12, x11
      	str	x11, [x9], #0x8
      	adds	x8, x8, #0x1
      	b.lo	0x5e84 <_next_batch+0xa14>
      	b	0x5c90 <_next_batch+0x820>
      	cmp	x21, #0xc0
      	ldp	q18, q17, [sp, #0x60]
      	ldr	q19, [sp, #0x50]
      	ldr	x15, [sp, #0xd0]
      	b.hi	0x5ed8 <_next_batch+0xa68>
      	mov	x8, #0x0                ; =0
      	adrp	x25, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x25, [x25, #0xa30]
      	mov	x26, #-0x1              ; =-1
      	ldr	x22, [sp, #0x48]
      	ldr	x27, [sp, #0x88]
      	ldr	x21, [sp, #0xa8]
      	ldr	x11, [sp, #0xb8]
      	b	0x5ff4 <_next_batch+0xb84>
      	cmp	x21, #0x3c1
      	adrp	x25, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x25, [x25, #0xa30]
      	mov	x26, #-0x1              ; =-1
      	ldr	x22, [sp, #0x48]
      	ldr	x27, [sp, #0x88]
      	ldr	x11, [sp, #0xb8]
      	b.hs	0x5f04 <_next_batch+0xa94>
      	mov	x8, #0x0                ; =0
      	ldr	x21, [sp, #0xa8]
      	b	0x5f94 <_next_batch+0xb24>
      	and	x8, x11, #0x30
      	movi.2d	v0, #0000000000000000
      	mov.b	v0[0], w24
      	ldr	x9, [sp, #0x90]
      	ldp	q1, q2, [x9]
      	ldp	q3, q4, [x9, #0x20]
      	ldp	q5, q6, [x9, #0x40]
      	ldp	q7, q16, [x9, #0x60]
      	cmeq.2d	v16, v16, #0
      	cmeq.2d	v7, v7, #0
      	uzp1.4s	v7, v7, v16
      	cmeq.2d	v6, v6, #0
      	cmeq.2d	v5, v5, #0
      	uzp1.4s	v5, v5, v6
      	uzp1.8h	v5, v5, v7
      	mvn.16b	v5, v5
      	cmeq.2d	v4, v4, #0
      	cmeq.2d	v3, v3, #0
      	uzp1.4s	v3, v3, v4
      	cmeq.2d	v2, v2, #0
      	cmeq.2d	v1, v1, #0
      	uzp1.4s	v1, v1, v2
      	uzp1.8h	v1, v1, v3
      	mvn.16b	v1, v1
      	uzp1.16b	v1, v1, v5
      	orr.16b	v0, v0, v1
      	shl.16b	v0, v0, #0x7
      	cmlt.16b	v0, v0, #0
      	umaxv.16b	b0, v0
      	fmov	w9, s0
      	and	w24, w9, #0x1
      	cmp	x11, x8
      	ldr	x21, [sp, #0xa8]
      	b.eq	0x5a8c <_next_batch+0x61c>
      	tst	x11, #0xc
      	b.eq	0x5ff4 <_next_batch+0xb84>
      	and	x9, x11, #0x3c
      	sub	x9, x8, x9
      	ldr	x10, [sp, #0xb0]
      	add	x10, x10, x8, lsl #3
      	and	x8, x11, #0x3c
      	movi.2d	v0, #0000000000000000
      	mov.h	v0[0], w24
      	add	x10, x27, x10
      	ldp	q1, q2, [x10], #0x20
      	cmeq.2d	v2, v2, #0
      	cmeq.2d	v1, v1, #0
      	uzp1.4s	v1, v1, v2
      	mvn.16b	v1, v1
      	xtn.4h	v1, v1
      	orr.8b	v0, v0, v1
      	adds	x9, x9, #0x4
      	b.ne	0x5fb4 <_next_batch+0xb44>
      	shl.4h	v0, v0, #0xf
      	cmlt.4h	v0, v0, #0
      	umaxv.4h	h0, v0
      	fmov	w9, s0
      	and	w24, w9, #0x1
      	cmp	x23, x8
      	b.eq	0x5a8c <_next_batch+0x61c>
      	sub	x9, x8, x11
      	ldr	x10, [sp, #0xb0]
      	add	x8, x10, x8, lsl #3
      	add	x8, x27, x8
      	ldr	x10, [x8], #0x8
      	cmp	x10, #0x0
      	cset	w10, ne
      	orr	w24, w24, w10
      	adds	x9, x9, #0x1
      	b.lo	0x6004 <_next_batch+0xb94>
      	b	0x5a8c <_next_batch+0x61c>
      	mov	x19, x15
      	bl	0x642ee8 <_writev+0x642ee8>
      	mov	x15, x19
      	ldp	q19, q18, [sp, #0x50]
      	ldr	q17, [sp, #0x70]
      	b	0x5ad4 <_next_batch+0x664>
      	mov	x0, x24
      	bl	0x7e1c <_parquet_scan_skip_group>
      	mov	x0, x24
      	bl	0x6ed0 <_parquet_scan_group_rows>
      	mov	w19, #0x0               ; =0
      	str	x0, [x20, #0x178]
      	mov	w21, #0x61b0            ; =25008
      	b	0x5784 <_next_batch+0x314>
      	ldrsw	x10, [x20, #0x170]
      	sub	x9, x9, x8
      	cmp	x9, x10
      	csel	x19, x9, x10, lo
      	and	w9, w8, #0x3ff
      	strh	w9, [x20, #0x1e4]
      	add	x8, x8, w19, sxtw
      	str	x8, [x20, #0x178]
      	b	0x5784 <_next_batch+0x314>
      	cbnz	w19, 0x60fc <_next_batch+0xc8c>
      	mov	w19, #0x0               ; =0
      	str	x9, [x20, #0x178]
      	b	0x5784 <_next_batch+0x314>
      	ldr	x0, [sp, #0x98]
      	bl	0x642ec4 <_writev+0x642ec4>
      	ldr	x0, [sp, #0xa0]
      	mov	x1, x27
      	bl	0x7260 <_parquet_scan_select>
      	mov	w21, #0x61b0            ; =25008
      	tbz	w24, #0x0, 0x60c8 <_next_batch+0xc58>
      	mov	w19, #0x0               ; =0
      	ldp	x24, x23, [sp, #0x8]
      	b	0x5784 <_next_batch+0x314>
      	mov	x0, x23
      	bl	0x642ec4 <_writev+0x642ec4>
      	mov	x0, x19
      	mov	x1, x27
      	bl	0x7260 <_parquet_scan_select>
      	ldr	x24, [sp, #0x8]
      	mov	x0, x24
      	bl	0x6ed0 <_parquet_scan_group_rows>
      	mov	w19, #0x0               ; =0
      	str	x0, [x20, #0x178]
      	ldr	x23, [sp, #0x10]
      	b	0x5784 <_next_batch+0x314>
      	bl	0x642ee8 <_writev+0x642ee8>
      	b	0x5790 <_next_batch+0x320>
      	mov	x23, #0x0               ; =0
      	mov	w8, #0x1                ; =1
      	strb	w8, [x20, #0x174]
      	b	0x63d4 <_next_batch+0xf64>
      	ldr	x0, [x20, #0x180]
      	bl	0x642edc <_writev+0x642edc>
      	str	xzr, [x20, #0x188]
      	ldr	w8, [x20, #0x280]
      	cmp	w8, #0x1
      	b.lt	0x6150 <_next_batch+0xce0>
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
      	b.lt	0x611c <_next_batch+0xcac>
      	ldr	x10, [sp, #0x38]
      	str	x10, [x20, #0x1d8]
      	ldrh	w8, [x20, #0x1e4]
      	ldr	x9, [x24, #0x90]
      	cbz	x9, 0x618c <_next_batch+0xd1c>
      	lsr	x11, x10, #3
      	lsr	x10, x8, #6
      	cmp	w8, #0x40
      	ldr	x16, [sp, #0x18]
      	b.lo	0x6198 <_next_batch+0xd28>
      	cmp	w8, #0xff
      	b.hi	0x61a0 <_next_batch+0xd30>
      	mov	x12, #0x0               ; =0
      	mov	w13, #0x0               ; =0
      	b	0x631c <_next_batch+0xeac>
      	mov	x13, x8
      	ldr	x16, [sp, #0x18]
      	b	0x6374 <_next_batch+0xf04>
      	mov	w13, #0x0               ; =0
      	b	0x6344 <_next_batch+0xed4>
      	cmp	w8, #0x400
      	b.hs	0x61b4 <_next_batch+0xd44>
      	mov	x12, #0x0               ; =0
      	mov	w13, #0x0               ; =0
      	b	0x62b8 <_next_batch+0xe48>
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
      	b.ne	0x61d8 <_next_batch+0xd68>
      	add.4s	v0, v2, v0
      	add.4s	v0, v3, v0
      	add.4s	v0, v4, v0
      	addv.4s	s0, v0
      	fmov	w13, s0
      	cmp	x12, x10
      	b.eq	0x6344 <_next_batch+0xed4>
      	tst	x10, #0xc
      	b.eq	0x631c <_next_batch+0xeac>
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
      	b.ne	0x62d8 <_next_batch+0xe68>
      	addv.4s	s0, v0
      	fmov	w13, s0
      	cmp	x12, x10
      	b.eq	0x6344 <_next_batch+0xed4>
      	sub	x14, x10, x12
      	add	x12, x11, x12, lsl #3
      	add	x12, x9, x12
      	ldr	d0, [x12], #0x8
      	cnt.8b	v0, v0
      	addv.8b	b0, v0
      	fmov	w15, s0
      	add	w13, w13, w15
      	subs	x14, x14, #0x1
      	b.ne	0x6328 <_next_batch+0xeb8>
      	and	x12, x8, #0x3f
      	cbz	w12, 0x6374 <_next_batch+0xf04>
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
      	ldr	x9, [x24, #0x90]
      	cbz	x9, 0x6398 <_next_batch+0xf28>
      	sub	w9, w19, #0x1
      	ldrh	w10, [x16, w9, sxtw #1]
      	sub	w8, w10, w8
      	cmp	w8, w9
      	cset	w8, eq
      	b	0x639c <_next_batch+0xf2c>
      	mov	w8, #0x1                ; =1
      	strb	w8, [x20, #0x264]
      	str	w19, [x20, #0x268]
      	mov	x8, #-0x1               ; =-1
      	lsl	x9, x8, x19
      	cmp	w19, #0x40
      	csinv	x8, x8, x9, eq
      	str	x8, [x20, #0x278]
      	str	x8, [x20, #0x270]
      	str	w19, [x20, #0x1a0]
      	ldr	x0, [x20, #0x158]
      	cbz	x0, 0x63d4 <_next_batch+0xf64>
      	mov	x1, x23
      	bl	0x15718 <_tess_projection_wrap>
      	mov	x23, x0
      	ldur	x8, [x29, #-0x68]
      	adrp	x9, 0x846000 <__RNvNtNtNtCs8Mbv00yxnRz_4core7unicode12unicode_data11conversions13UPPERCASE_LUT+0x1b8>
      	ldr	x9, [x9, #0xf38]
      	ldr	x9, [x9]
      	cmp	x9, x8
      	b.ne	0x641c <_next_batch+0xfac>
      	mov	x0, x23
      	add	sp, sp, #0x3d0
      	ldp	x29, x30, [sp, #0x50]
      	ldp	x20, x19, [sp, #0x40]
      	ldp	x22, x21, [sp, #0x30]
      	ldp	x24, x23, [sp, #0x20]
      	ldp	x26, x25, [sp, #0x10]
      	ldp	x28, x27, [sp], #0x60
      	ret
      	add	x0, sp, #0x2a8
      	bl	0x62e2a0 <_parquet_raise>
      	bl	0x62e560 <_next_batch.cold.1>
      	bl	0x643008 <_writev+0x643008>
