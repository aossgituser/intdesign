# Chief Architect format code

Atelier's [native format library](../../src/format/lib.rs) adapts Rust code from [aossgituser/projviewer at 863133a44a6fdb911210c0a918f3201679567560](https://github.com/aossgituser/projviewer/tree/863133a44a6fdb911210c0a918f3201679567560/src). The other files in this directory describe the original implementation at that revision. Some links and features in those notes refer to the upstream repository.

The local library includes the plan decoder, geometry and material handling, furniture presets, placement history, validated copy writer and associated format tests. Atelier uses its own session storage, interface and AI requests. The upstream desktop application, companion project storage, providers, model importers for unrelated formats, examples and sample projects are excluded.

Cargo compiles these modules directly from this repository. Changes to the upstream project do not change Atelier. When porting a format change, check the record layouts against the relevant notes, run the format tests and reimport a new copy of each affected plan. Keep private samples outside the repository.
