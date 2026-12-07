# Brief

**Question:** Build a MATLAB-style desktop IDE (egui) on top of Jupyter kernels; re-familiarise with the current (much changed) code, make one change in app/, rebuild and fix errors.

**Purpose:** The person wants the MATLAB desktop layout driving real Jupyter kernels, and asked for the current code to be re-checked before any further change because it drifted from memory.

**Targets:**
- /home/noel/Documents/teste/julialab (person's own project, readable)
- /run/user/1000/doc/8W0Rs0kd5xvNe7_xLSxPcw/matlab (clean room, not read)

**Constraints:**
- Clean room for the matlab target
- Rust + eframe/egui in app/
- No reference pictures in reference/
- Only files inside app/ may change
- No git in the sandbox, so no diffs; re-read files instead

**Done when:** App builds clean, runs real kernels from the Command Window and editor, draws figures, docks panels like MATLAB, runs `-batch`/`-logfile` headless with correct exit codes, and supports --screenshot.
