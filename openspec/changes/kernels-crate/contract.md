# relkernels: the architecture contract

`relkernels` holds the kernels, the functions over a batch of rows kept
by columns, that more than one SQL engine can use. These rules keep it
free of the engine it came from and as fast as it was there. Each rule
says what must not happen and why; how the code is laid out is left to
the work.

## Rules

### Free of Tessera
The crate builds without PostgreSQL and without any crate of Tessera but
`relhash`, so that another engine can take it as it is.
- **Checked by:** `.github/workflows/ci.yml::cargo publish --dry-run
  --locked -p relhash -p relkernels`; `.github/workflows/ci.yml::echo
  relhash | diff -u - target/relkernels-deps.txt`

### No format of one engine
No storage format, error code or record of one engine lives in the
crate, so that a change of such a format never touches it, and no engine
carries another's. A result that follows one engine where engines differ
is named as such in the text of its item.
- **Checked by:** agent review — list every public item the change adds
  or changes; report each one that reads or writes the bytes of one
  engine's value, names its error codes or lays out its records, and
  each whose result follows one engine without its text saying so

### Unsafe code in one module
Unsafe code of the library lives only in the module of vector code, so
that the rest of it needs no argument for its memory. Tests and examples
may read their own buffers with it.
- **Checked by:** agent review — list every place of the library that
  allows or holds unsafe code, tests and examples left out; report each
  one outside `simd`

### A small surface
The public API grows only with a reason the change gives, so that what
callers rely on stays small.
- **Checked by:** `.github/workflows/ci.yml::diff -u
  openspec/changes/kernels-crate/public-api.txt target/public-api.txt`

### No cost to Tessera
A hot loop of Tessera compiles no longer through the crate than before
the change, but where counters show that it loses nothing, so that
sharing the code costs its first user nothing.
- **Checked by:** agent review — run `tessera-bench --base <base>
  --disasm` on every benchmark program and with `--module kernels`, and
  list every loop longer than the base's, each with its reason and the
  runs of the counters

## Forecast

### A column in another form
Values packed or encoded in a new way, such as Arrow's arrays, touch the
caller's implementation of the crate's traits: no kernel.

### An error without memory
An error of one word in place of `anyhow` touches every public call of
the crate, the readers of `tessera-capi`, and the classes of errors of
`tessera-kernels`: no loop of a kernel, and no status of the C API.

### Floats for another engine
Kernels of floats that two engines share touch a new module of the crate
and `float` of `tessera-kernels`, which keeps PostgreSQL's errors: no
other kernel, and no trait.
