# Plan

1. [done] Read the launcher script's options and record what the desktop is — Only readable part of the target; fixes which start-up switches the rebuild must honour
2. [done] Run real kernels from inside the sandbox — Kernels live outside the Flatpak sandbox; they start on the host via flatpak-spawn
3. [done] Draw figures inside the app when the kernel has no plotting library — Host Python has no matplotlib, so plots would otherwise fail
4. [done] Prove the nine chart kinds really draw, with real kernel data — Unit tests plus --selftest chart on a live Python kernel
5. [done] Keep the mechanics sheet in step with the code — MECHANICS.md and mechanics.json now describe docking, batch mode, look check, icons and checks
6. [done] Painéis móveis como no MATLAB (dock.rs + drag/menu/presets) — 4 panels, 4 zones, drag by header, context menu, View menu, persisted in state.json
7. [done] Ícones com relevo ao estilo do MATLAB — Drawn with block/triangle shading, product accent colours
8. [done] Opções -batch e -logfile do lançador — Closed the two launcher switches the mechanics sheet still listed as missing
9. [done] Ferramenta para comparar o visual (--selftest look) — Turns the blocked look step into one command that says where we are furthest from the real MATLAB
10. [blocked] Ajustar o visual do MATLAB — Só falta a matéria-prima: 2-3 capturas PNG do MATLAB R2026b em reference/ (a instalação está fora da sandbox). Depois é correr --selftest look e corrigir as faixas que ele aponta
