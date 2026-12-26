# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.3](https://github.com/arlyon/omnipotent/compare/omnipotent-pack-v0.2.2...omnipotent-pack-v0.2.3) - 2026-12-26

### Added

- build offline collections and sync signed single-object releases
- verify OMNIBIN search and pack grouped, compressed Wikipedia records
- build and benchmark RAM-budgeted hierarchical search across v2 bundles
- pack INT8 v2 bundles and benchmark streaming search on ESP32-S31

### Other

- Merge origin/main, retaining packer 0.2.2 and integrated worker truncation
- Support typed resource directories and tide stations in OMNIBIN v1
- Integrate the device library, signed collections, HTTP contracts, reader and offline maps

## [0.2.2](https://github.com/arlyon/omnipotent/compare/omnipotent-pack-v0.2.1...omnipotent-pack-v0.2.2) - 2026-12-22

### Added

- *(omnipotent-pack)* optionally truncate worker embeddings before storage

## [0.2.1](https://github.com/arlyon/omnipotent/compare/omnipotent-pack-v0.2.0...omnipotent-pack-v0.2.1) - 2026-11-20

### Other

- separate executable packages and use Mise for builds

## [0.2.0](https://github.com/arlyon/omnipotent/releases/tag/omnipotent-pack-v0.2.0) - 2026-11-20

### Changed

- Use Fjall worker directories for Wikipedia preparation, embedding, resume, and merge.
- Run `omnipotent-pack finalize --input WORKER --output BUNDLE.bin` separately, without loading the embedding model.
- Write a packed, read-only bundle with one 256-dimensional vector and one IVF-PQ code per passage. The previous database files are no longer supported.

## [0.1.0](https://github.com/arlyon/omnipotent/releases/tag/omnipotent-pack-v0.1.0) - 2026-11-18

### Added

- add typed Wikipedia pipeline and standalone embedding packer
