#!/usr/bin/env bash
# Run `mise run verify` from the repository root (Linux x86-64).
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
cache=$root/.cache/verify
release=nightly-2026.12.19-ab0f217
sha=46d140932de26d90d118986660b98619af7a0c6dd26170fbc42ec0034d62d641
export RUSTUP_TOOLCHAIN=nightly-2026-11-25
export CARGO_TARGET_DIR=$cache/target

# The upstream release bundles matching Charon and precompiled Lean models.
if [[ ! -f $cache/$release.ready ]]; then
    mkdir -p "$cache"
    archive=$cache/$release.tar.gz
    curl -fLSs "https://github.com/AeneasVerif/aeneas/releases/download/$release/aeneas-linux-x86_64.tar.gz" -o "$archive"
    echo "$sha  $archive" | sha256sum -c -
    tar -xzf "$archive" -C "$cache"
    (cd "$cache/backends/lean" && lake exe cache get)
    touch "$cache/$release.ready"
fi

# Never accept an old translation if extraction fails or emits nothing.
out=$(mktemp -d "$cache/arithmetic.XXXXXXXX")
trap 'rm -r -- "$out"' EXIT
extract() {
    local crate=$1
    shift
    local args=()
    for item in "$@"; do args+=(--start-from "$item"); done
    if [[ $crate == omnipotent-format ]]; then
        for item in crate::bundle::{read_header,read_book,read_words,read_offsets,read_vectors,read_codes,read_passages,row_count,arena_size,zero_padding}; do
            args+=(--opaque "$item")
        done
    fi
    "$cache/charon" cargo --preset aeneas --sysroot default "${args[@]}" \
        --dest-file "$out/${crate//-/_}.llbc" -- -p "$crate" --lib --locked
}
extract omnipotent-format crate::bundle::{inverse_norm,Header::bias,Header::step,prepare_lut,normalized_score,candidate_score} \
    crate::bundle::{Header::from_tag,Header::regroup,Header::validate,Directory::checked_range,boundaries,article_slice,section,payload,Bundle::parse}
extract micropq crate::search::{Batch::unscaled,negative_score,cutoff_delta} \
    crate::search::{scan_bounded,dispatch_chunk,routing_rank,select_roots,leaf_span} \
    crate::{cache_plan,root_group,coarse_root,transpose_tile} \
    crate::storage::{trim,direct,chunk,plan} \
    '{impl core::cmp::Ord for crate::Rank}::cmp'
"$cache/charon" rustc --preset aeneas --sysroot default --dest-file "$out/stream.llbc" -- \
    --edition=2024 --crate-type lib bins/omnipotent-pack/src/output/stream.rs
"$cache/charon" rustc --preset aeneas --sysroot default --dest-file "$out/packing.llbc" -- \
    --edition=2024 --crate-type lib crates/omnipotent-embed/src/chunkers/packing.rs
"$cache/charon" rustc --preset aeneas --sysroot default --dest-file "$out/address.llbc" -- \
    --edition=2024 --crate-type lib crates/omnipotent-format/src/v1/address.rs
"$cache/charon" rustc --preset aeneas --sysroot default --dest-file "$out/delegate.llbc" -- \
    --edition=2024 --crate-type lib crates/omnipotent-core/src/delegate.rs
"$cache/charon" rustc --preset aeneas --sysroot default --dest-file "$out/lifecycle.llbc" -- \
    --edition=2024 --crate-type lib crates/omnipotent-core/src/lifecycle.rs
"$cache/charon" rustc --preset aeneas --sysroot default --dest-file "$out/semantics.llbc" -- \
    --edition=2024 --crate-type lib crates/microbm25/src/semantics.rs
cd "$out"
mkdir OmnipotentFormat Micropq
translate=("$cache/aeneas" -backend lean -loops-to-rec -warnings-as-errors)
"${translate[@]}" -split-files -dest OmnipotentFormat omnipotent_format.llbc
# Keep existing theorem names and audited contracts while extracting the moved implementation.
"${translate[@]}" -split-files -namespace omnipotent_index -dest Micropq micropq.llbc
"${translate[@]}" -dest . stream.llbc
"${translate[@]}" -dest . packing.llbc
"${translate[@]}" -dest . address.llbc
"${translate[@]}" -dest . delegate.llbc
"${translate[@]}" -dest . lifecycle.llbc
"${translate[@]}" -dest . semantics.llbc
paths=$(cd "$cache/backends/lean" && lake env printenv LEAN_PATH)
export LEAN_PATH="$out:$paths"
cp "$root"/verification/{Types,Funs}External.lean OmnipotentFormat/
cp "$root/verification/IndexExternal.lean" Micropq/FunsExternal.lean
cp "$root"/verification/{Lexical,Cancellation,Delegation,Grouped,Chunking,Dot,Arithmetic,Layout,Lut,Scoring,Cutoff,TopK,Rerank,Storage,Catalog,Page,Wire,Bundle,Read,Write,Mount,Routing,Execution}.lean .
for module in OmnipotentFormat/{TypesExternal,Types,FunsExternal,Funs} Micropq/{Types,FunsExternal,Funs} Stream Packing Address Delegate Lifecycle Semantics Dot; do
    lean -o "$module.olean" "$module.lean"
done
lean -o Arithmetic.olean Arithmetic.lean | tee proof.log
for module in Lexical Cancellation Delegation Chunking Grouped Layout Lut Scoring Cutoff TopK Rerank Storage Catalog Page Wire Bundle Read Write Mount Routing Execution; do
    lean -o "$module.olean" "$module.lean" | tee -a proof.log
done
for theorem in dot_spec sub_dot_spec bias_spec step_spec inverse_norm_spec lut_step_spec \
    normalized_score_spec candidate_score_spec scaled_bounds lut_sum_bound negative_score_spec \
    cutoff_delta_spec lut_entry_bounds prepare_lut_spec ValidLut.score_error \
    lookup_sum_spec scoring_spec unscaled_spec ValidParams.cutoff_bounds cutoff_spec \
    parts_spec rank_cmp_spec ranking_stable cutoff_rank_spec \
    Page.{scan_page_spec,catalog_key,catalog_page,heap_witness} \
    Shortlist.{permuted,size,provenance,replace_spec,merge,offer_spec,scan,worker_merge} \
    Layout.{from_tag_spec,regroup_spec,validate_spec,validated_scales,padding_spec,directory_spec} \
    Layout.{books_spec,codes_spec,vectors_spec,norms_spec,passages_spec,pair_spec,range_spec} \
    Layout.{boundaries_spec,table_pair,slice_spec,reader_agreement} Rerank.{row_spec,two_pass} \
    Storage.{trim_spec,address_spec,direct_spec,plan_spec,chunk_spec,directory_window,reuse_window} \
    Storage.{budget_spec,progress,dispatch_spec,scan_spec,coverage} \
    Catalog.{select_keys,prefix_budget,isolation,other_owner} \
    Wire.{section_spec,read_prefix,header_size,header_spec,header_roundtrip,array_roundtrip,payload_spec} \
    V2.{many_spec,lengths_spec,regroup,row_identity,header_fields,directory_roundtrip,roundtrip} \
    V2.{directory_sound,decode_sound,unique,rust_payload,rust_directory,rust_directory_sound,rust_parse,rust_write} \
    Mount.{cache_spec,cached_directory,prefix_read,tile_spec,tile_roundtrip,same_book,remove,publish,reuse,shared_key} \
    Routing.{coarse_spec,group_spec,rank_spec,root_score,distinct_order,select_roots,provenance} \
    Routing.{selected_pair,span_spec,route_coverage} \
    Execution.{physical_row,roundtrip,end_to_end}; do
    printf '%s\n' "$theorem" >> audited.txt
    axioms='propext, Classical.choice, Quot.sound'
    case $theorem in
        V2.regroup) axioms='propext' ;;
        Catalog.prefix_budget|Wire.read_prefix) axioms='propext, Quot.sound' ;;
    esac
    grep -Fxq "'Omnipotent.$theorem' depends on axioms: [$axioms]" proof.log || {
        echo "Missing proof or unexpected axioms: $theorem" >&2
        exit 1
    }
done

# Separate until the additional contracts have their own baseline review.
for theorem in Lexical.{accumulate_spec,partition_spec,frequency_bound,varint_roundtrip,gap_roundtrip} \
    Lexical.{next_doc_spec,combine_spec,pruning_spec,align_spec} \
    Chunking.pack_spec Grouped.spans_spec Grouped.frame_spec Page.scan_with_spec \
    Delegation.{decide_spec,select_spec,unhandled_inert} \
    Cancellation.{reserve_spec,transition_spec,cancellation_spec,workspace_spec}; do
    axioms='propext, Classical.choice, Quot.sound'
    case $theorem in
        Lexical.frequency_bound|Lexical.varint_roundtrip) axioms='propext, Quot.sound' ;;
    esac
    grep -Fxq "'Omnipotent.$theorem' depends on axioms: [$axioms]" proof.log || {
        echo "Missing proof or unexpected axioms: $theorem" >&2
        exit 1
    }
done

# A passing axiom audit alone cannot detect a weaker proposition. Snapshot
# the checked contract closure and trusted external models, never proof bodies.
mkdir contracts
lean "$root/verification/Contracts.lean"
cp "$root"/verification/{TypesExternal,FunsExternal,IndexExternal}.lean contracts/
(cd contracts && LC_ALL=C sha256sum -- * | LC_ALL=C sort -k2) > contracts.sha256
diff -u "$root/verification/contracts.sha256" contracts.sha256 || {
    echo 'Contract drift: review the statement, assumptions and model changes before updating the baseline.' >&2
    exit 1
}
