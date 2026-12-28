# Third-party assets

Fonts, icons and other assets in the repository, with their licence. Every one is compatible with
GPL-3.0-or-later; check the licence before adding a new one (`CLAUDE.md`, rule 2). Rust crates are listed by
`cargo deny` and, in the app, by the generated third-party notice (`docs/screens.md` § 6.19).

| Asset | Where | Licence | Notes |
| --- | --- | --- | --- |
| Sora 700 (The Sora Project Authors) | the «DiskDome» wordmark in `crates/ui/ui/assets/brand/logo-*.svg` and `social.png` | SIL Open Font License 1.1 (`crates/ui/ui/assets/brand/OFL-Sora.txt`) | letters converted to outlines; the font file is not shipped |
| Inno Setup 7 (Jordan Russell, Martijn Laan) | not in the repository: `scripts/installer.ps1` compiles `installer/diskdome.iss` with it, and its setup and uninstall program wraps DiskDome's files in the installer | Inno Setup License: use for any purpose, commercial included, and redistribution, keeping its copyright notice and web address (it shows them itself), not misrepresenting its origin, marking modified versions | the setup program is a separate program that carries DiskDome's files, not a work built from them (an aggregate, GPL-3.0 § 5), and its terms ask nothing of DiskDome's code; the authors ask commercial users to buy a licence, a request outside the licence text |
| Lucide icons (Lucide Icons and Contributors; some derived from Feather, MIT), lucide-static 1.71.0 | the SVGs in `crates/dome-ui/ui/icons/` | ISC (`crates/dome-ui/ui/icons/LICENSE-lucide.txt`, with Feather's MIT notice) | unchanged files, each with its licence header; the version is checked by `crates/ui/tests/design_icons.rs` |
