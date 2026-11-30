# Changelog

All notable changes to this project will be documented in this file. See [conventional commits](https://www.conventionalcommits.org/) for commit guidelines.

---
## [decision-rs-v0.8.1](https://github.com/tyrchen/decision-rs/compare/decision-rs-v0.8.0..decision-rs-v0.8.1) - 2026-11-30

### Bug Fixes

- report rate limits instead of timeouts when the retry wait exceeds the deadline (0.8.1) (#9) - ([7dbaced](https://github.com/tyrchen/decision-rs/commit/7dbacedd70dafa3a2ceff865994370fb98a65eda)) - Tyr Chen

---
## [decision-rs-v0.8.0](https://github.com/tyrchen/decision-rs/compare/decision-rs-v0.7.0..decision-rs-v0.8.0) - 2026-11-30

### Features

- add OAuth bearer-token authentication and bump to 0.8.0 (#8) - ([4096bcf](https://github.com/tyrchen/decision-rs/commit/4096bcf31aafe81e1b307e64868664734da9b3aa)) - Tyr Chen

### Other

- Update CHANGELOG.md - ([77717ab](https://github.com/tyrchen/decision-rs/commit/77717ab15b8f5066c194882ce1586a0a7166586f)) - Tyr Chen
- Update CHANGELOG.md - ([c15d4a7](https://github.com/tyrchen/decision-rs/commit/c15d4a7f0c739c7acfabcc36e08504a476be0a3a)) - Tyr Chen

---
## [decision-rs-v0.7.0](https://github.com/tyrchen/decision-rs/compare/decision-rs-v0.6.0..decision-rs-v0.7.0) - 2026-11-17

### Features

- add image evidence for OpenAI and Gemini and bump to 0.7.0 - ([9477ce8](https://github.com/tyrchen/decision-rs/commit/9477ce87829da1166923362ddf40bf27f239c133)) - Tyr Chen

### Other

- Update CHANGELOG.md - ([515fd47](https://github.com/tyrchen/decision-rs/commit/515fd479717dfb56eb77152ab513751ca1b54377)) - Tyr Chen
- Update CHANGELOG.md - ([6bae352](https://github.com/tyrchen/decision-rs/commit/6bae3529a7a9eb82980be5b0ac705cfbe9a14656)) - Tyr Chen
- Merge pull request #6 from tyrchen/feat/image-evidence

feat: add image evidence for OpenAI and Gemini and bump to 0.7.0 - ([2c37aeb](https://github.com/tyrchen/decision-rs/commit/2c37aeb7a771c7f42ced5ecbf109d7e81d6781f9)) - Tyr Chen

---
## [decision-rs-v0.6.0](https://github.com/tyrchen/decision-rs/compare/decision-rs-v0.5.1..decision-rs-v0.6.0) - 2026-11-12

### Features

-  [**breaking**]add Gemini Decisions provider and bump to 0.6.0 - ([2c51a0b](https://github.com/tyrchen/decision-rs/commit/2c51a0ba85cc77ea0065550c57a67ca6f738fb94)) - Tyr Chen

### Other

- Update CHANGELOG.md - ([3a60c65](https://github.com/tyrchen/decision-rs/commit/3a60c650dd57978568bfdf020d0b9cf179d6b440)) - Tyr Chen
- Merge pull request #5 from tyrchen/feat/gemini-decisions

feat!: add Gemini Decisions provider and bump to 0.6.0 - ([0e4226d](https://github.com/tyrchen/decision-rs/commit/0e4226dc1e99e60ffc427597480af034f59ba50c)) - Tyr Chen

---
## [decision-rs-v0.5.1](https://github.com/tyrchen/decision-rs/compare/decision-rs-v0.5.0..decision-rs-v0.5.1) - 2026-10-26

### Features

- support Jev 1.14 and bump to 0.5.1 - ([d19e502](https://github.com/tyrchen/decision-rs/commit/d19e50203d8aa68b8400ce297916becdd2011ee2)) - Tyr Chen

### Other

- Update CHANGELOG.md - ([c3f13f2](https://github.com/tyrchen/decision-rs/commit/c3f13f2908c44f44201fcbd256c2cf910ce692af)) - Tyr Chen
- Merge pull request #4 from tyrchen/feat/jev-1.14

feat: support Jev 1.14 and bump to 0.5.1 - ([ba05144](https://github.com/tyrchen/decision-rs/commit/ba05144cd211b6b10b5bc88e8a14f00b8746a7a5)) - Tyr Chen

---
## [decision-rs-v0.5.0](https://github.com/tyrchen/decision-rs/compare/v0.2.0..decision-rs-v0.5.0) - 2026-10-26

### Documentation

- update READMEs for 0.2.0 provider configuration - ([0008e9b](https://github.com/tyrchen/decision-rs/commit/0008e9be684a999e8d4cc4e30980890b9a88ce95)) - Tyr Chen

### Features

-  [**breaking**]unify decision backends and add OpenAI Decisions - ([795df5d](https://github.com/tyrchen/decision-rs/commit/795df5d2cb55b04e57295554aa7c4d012a677232)) - Tyr Chen
-  [**breaking**]rename SDK to decision-rs 0.4.0 - ([3f7fa93](https://github.com/tyrchen/decision-rs/commit/3f7fa937a2f66ddcdfede547c67adbd8c58f1325)) - Tyr Chen
- integrate Cloudflare Clef decision models - ([af59158](https://github.com/tyrchen/decision-rs/commit/af591581995ed88404e9cbbe8b55a92bb633718c)) - Tyr Chen

### Miscellaneous Chores

- bump version to 0.5.0 - ([cf7c0ad](https://github.com/tyrchen/decision-rs/commit/cf7c0ad05c66522c40868fb9a5044848c493efc3)) - Tyr Chen

### Other

- Merge pull request #1 from tyrchen/feat/unified-decision-backends

feat!: unify decision backends and add OpenAI Decisions - ([e7d4ea7](https://github.com/tyrchen/decision-rs/commit/e7d4ea77f18115d01364fe5e29939a20a64c4a14)) - Tyr Chen
- Merge pull request #2 from tyrchen/chore/rename-decision-rs-0.4.0

Rename SDK to decision-rs and bump version to 0.4.0 - ([db3e663](https://github.com/tyrchen/decision-rs/commit/db3e663ff664e40c80b6526281fe13f9b7e7454d)) - Tyr Chen
- Merge pull request #3 from tyrchen/feat/cloudflare-clef

feat: integrate Cloudflare Clef decision models - ([8d39880](https://github.com/tyrchen/decision-rs/commit/8d39880b535bc6f2fa3fccf68df1eeed22a34eac)) - Tyr Chen

### Tests

- make queued deadline regression deterministic - ([0e87216](https://github.com/tyrchen/decision-rs/commit/0e87216fe020725abe8b6099f33ae539ee968759)) - Tyr Chen

---
## [0.2.0] - 2026-10-09

### Features

- implement jev and jev-macros crates per jev-sdk-design.md - ([013b61a](https://github.com/tyrchen/decision-rs/commit/013b61a9c43c96fdcea3e9b2f425a640819a0dab)) - Tyr Chen
- rename package to jev-rust, adopt prior-art API improvements, add examples - ([382c393](https://github.com/tyrchen/decision-rs/commit/382c393a0040e9a1aad4d0bfc207cecaf5dfe226)) - Tyr Chen
- support loading cases from yaml file - ([91ac5c8](https://github.com/tyrchen/decision-rs/commit/91ac5c8847ec1c83dab47bd598d12b5dcbbe9cbf)) - Tyr Chen
- release 0.2.0 with OpenRouter and TypeSafe AI support - ([398d4be](https://github.com/tyrchen/decision-rs/commit/398d4beea65138bb4d8f3bd10684f2f28c3324f1)) - Tyr Chen

### Miscellaneous Chores

- init the project - ([a3ec880](https://github.com/tyrchen/decision-rs/commit/a3ec8809482f5d625483a2610a1af827ba88e4c1)) - Tyr Chen
- rename to jev-typed for publishing - ([3435ef0](https://github.com/tyrchen/decision-rs/commit/3435ef0a62bec7fd2d1400e6f66c79bf799192f2)) - Tyr Chen

<!-- generated by git-cliff -->
