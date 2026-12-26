# Omnipotent

Every collection listed in the registry index MUST be wrapped in OMNIBIN. Native formats such as PMTiles belong inside the container as resource payloads, never as standalone index entries.

There must be one canonical way to perform each operation. Remove superseded paths instead of retaining them for backwards compatibility. Never require callers to opt in to the correct or faster implementation. Keep alternative implementations only for a concrete trade-off, and explain the cost, benefit, and selection rule where the choice is made. Benchmarks must exercise the same path as the workload they claim to measure; label reference controls separately.

Do not introduce whitelists, feature flags, special cases, or opt-ins unless the user explicitly requests them.

There are no production deployments. Forward compatibility is not required: old readers do not need to read new files. Keep the current format version when loosening restrictions or adding capabilities that preserve the meaning of existing valid files.
