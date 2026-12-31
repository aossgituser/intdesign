# Atelier

Rust desktop interior design workspace for Chief Architect. Built with egui and an [in-repository Chief Architect format library](docs/format/ORIGIN.md). This is an experimental editor. Keep your original project and review any exported copy in Chief Architect.

## Run

Install stable Rust (tested with 1.94 on Linux x86-64), a platform C/C++ toolchain and an OpenGL-capable desktop. Cargo downloads dependencies from crates.io. The build requires no additional Git checkout or GitHub credentials.

```sh
cargo run --locked
# Or open directly
cargo run --release --locked -- "/path/to/House.CAproj"
```

For the Linux binary archive, extract it and launch `./atelier` from a desktop terminal. Windows and macOS builds have not been tested.

**Offline walkthrough** — Try sample room → Use sample palettes → choose one → Choose a room → Start a manual layout. Orbit the model, expand a piece, change its dimensions and colour, then save a session. The sample contains no Chief archive and cannot produce one. You can also import an existing render and furnish manually.

## Working with a house

1. Open a .CAproj and choose the embedded plan if prompted. Add reference images in one or more batches. Use JPEG, PNG or WebP.
2. Enter an OpenAI API key in the sidebar or set `OPENAI_API_KEY` before launch. Choose **Generate palettes with AI**, then select a single scheme. The five swatches represent wall, floor, upholstery, wood and accent colours.
3. Pick a room. Check the generated plan against the house. Blue lines indicate windows and orange lines indicate doors or other openings. The plan uses nearby wall axes and recorded room extents. Adjacent walls can appear, especially in open or irregular rooms. Edit the style and camera notes, then choose **Render with AI**.
4. Select a view, describe a change and choose **Revise with AI**. Each result is a separate view, so any earlier image can be revised again. Save PNGs independently.
5. Choose **Extract items with AI** on the preferred image. Check the numbered footprints against the plan and compare the 3D furniture preview with the source image. Expand a row to change dimensions or placement. Positions are metres from room centre, X right and Z down. Lift starts at floor level. Positive degrees turn counterclockwise from facing right. Exclude unsuitable pieces or change the library match.
6. Extraction also places details from English finish descriptions. For existing sessions, click **Add room details from schedule**. Review the added rows, adjust colours, dimensions and lift or uncheck any unwanted symbol. Wall paint is represented by removable 4 mm panels clipped to axis-aligned wall strips and openings. These leave native wall materials intact. Adjacent tall windows share pleated curtains and a rod. Cushion and accessory placement uses imported sofa and coffee table dimensions. Check seat and tabletop heights, wall alignment and clearances in Chief Architect. Unsupported geometry may leave gaps. The command skips model types already listed, including unchecked rows.
7. Save the JSON schedule and **Export new .CAproj** using a fresh filename. Export applies included items and checked native material matches from the current view. Review the proposed material names and slot counts. Adjust the RGB swatch and comma-separated search terms or uncheck a change. For older sessions and manual designs, choose **Match existing finishes to palette**. Free-text schedule edits are descriptive. Confirm room, floor, orientation, dimensions, clearances, colours and save/reopen behaviour in Chief Architect before relying on it.

**Save session** writes a new unencrypted .studio file containing references, palettes, prompts, views and layouts. Save before closing, replacing a project or restoring a session. Reopen the same unchanged archive and plan first, then restore. Sample sessions restore from a fresh launch.

## Native scope

The [format notes](docs/format/README.md) are copied from [Projviewer at 863133a](https://github.com/aossgituser/projviewer/tree/863133a44a6fdb911210c0a918f3201679567560/docs/format). References from those notes to implementation files, samples and tests refer to the upstream tree.

The writer supports compatible X17/X18 plans with the required native tables. It checks source bytes and validates written changes before publishing a new archive. It refuses to overwrite an existing project. Its internal verification does not certify acceptance or resaving by Chief Architect.

The 20 basic models and 11 detailed variants are static symbols. Existing furnishings remain unless you explicitly choose reconstruction and export a checked replacement. The 3D preview shows new pieces and an illustrative rectangular floor. It does not show the whole house or check collisions. The exporter matches material name fragments and RGB against usable project materials. It can update uniquely bound sofa upholstery and legs, coffee tables, mantel components and picture frames whose placement centres fall inside the selected room bounds. Check adjacent spaces in irregular or overlapping rooms. X18 room records with unambiguous paired assemblies also support the exposed floor covering and final zero-depth ceiling paint layer. Shared wall definitions, other built-ins and unmatched finishes require manual work. The preview excludes these native finish edits. AI estimates may miss items or change architecture. Measurements and products need independent verification.

## Detailed reconstruction

In Furniture & finishes choose **Reconstruct detailed furniture**. The engine upgrades the scheduled models using procedural meshes with separate part finishes. It can fit a sofa or coffee table to a native placement within 15 cm on the selected floor. Check rows marked **Replace**. Exporting one removes that source instance in the copy only. Uncheck the row to retain its original. Excluded rows named “Existing …” can become checked replacements during reconstruction. Review nearby unmatched furniture for duplicates.

Choose a detailed model directly in a row for manual control. Examples include a pleated linen drape, a fringed throw, a vase with stems, a drum shade lamp and a branching olive tree. Size the tree by its canopy. The medallion rug includes a generated diffuse map in the archive. The viewport approximates it with a flat colour. Designs use generated shapes and inferred dimensions, so check seat heights, foliage and textile clearance against the reference.

**Fit detailed models with AI** optionally sends the reference render, wireframe, dimensions and the selected detailed model rows (type, placement, dimensions and colour) for vision-based fitting. The result is a separate revision. Placement is locked. Existing replacement sizes are preserved. Other dimension adjustments are limited to 25% per axis. This step requires an OpenAI model with image input and JSON output through Chat Completions. Set `ATELIER_VISION_MODEL` to the model ID available in your account. The default is `gpt-4.1`. The key comes from `OPENAI_API_KEY` or, if unset, `ASTRA_API_KEY`. Only use keys issued for api.openai.com.

## API use and privacy

AI actions are optional and billable. The client sends requests directly to api.openai.com. The archive and key are excluded from session data, and the archive stays local. Palette analysis sends resized photos (up to 900 px per side) to the selected vision model in batches of 12 and combines larger sets with another request. Image edits use gpt-image-1 with the plan, room name, dimensions, design prompt, first 14 references and the selected prior render for revisions. Extraction sends the final image, plan and dimensions to the selected vision model. Use only images and plans you can share. Network, account, context and model limits apply.

## Verification

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Tests use a local HTTP fixture, generated geometry and in-memory furniture. To exercise the actual writer with your own compatible sample containing a first-floor room larger than 2 × 2 m, run the following in a POSIX shell. Omit CHIEF_PLAN for a single-plan archive. The test inserts a resized chair, rotates it 90 degrees and reimports the copy. It checks the chair transform, room geometry, original file digest, overwrite protection and raw contents of all unrelated archive members. The output is temporary by default. Set CHIEF_OUTPUT to a new .CAproj path to retain it. Run separately for each embedded plan in a multi-plan project. Verify the resulting copies in Chief Architect before using them for design work.

```sh
CHIEF_SAMPLE="/path/to/House.CAproj" CHIEF_PLAN="Plans and Layouts/House.plan" cargo test --locked chief_copy_roundtrip -- --ignored
```
