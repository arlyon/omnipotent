import Semantics
open Aeneas Aeneas.Std Result
namespace Omnipotent.Lexical

-- The reader folds unsigned segment counters, starting at zero. Work over ℕ
-- for the reference total so overflow is observable, not an equality modulo 2^64.
def accumulate : List U64 → U64 → Option U64
  | [], acc => some acc
  | x :: xs, acc => (acc.checked_add x).bind (accumulate xs)

private theorem checked (x y : U64) : match U64.checked_add x y with
    | some z => z.val = x.val + y.val
    | none => 2^64 ≤ x.val + y.val := by
  have h := UScalar.add_equiv x y
  simp only [U64.checked_add, core.num.checked_add_UScalar, Option.ofResult]
  split at h <;> simp_all [UScalar.inBounds]

theorem accumulate_spec (xs : List U64) (acc : U64) :
    let n := acc.val + (xs.map fun x => x.val).sum
    (accumulate xs acc).map (fun x => x.val) = if n < 2^64 then some n else none := by
  induction xs generalizing acc with
  | nil =>
    have bound : acc.val < 2^64 := acc.bv.isLt
    simp [accumulate]
    exact bound
  | cons x xs ih =>
    have h := checked acc x
    cases step : acc.checked_add x with
    | none =>
      rw [step] at h
      simp only [accumulate, step, Option.bind_none, Option.map_none, List.map_cons, List.sum_cons]
      split <;> first | rfl | omega
    | some next =>
      rw [step] at h
      simp only [accumulate, step, Option.bind_some, List.map_cons, List.sum_cons]
      rw [ih]
      simp only [show next.val = acc.val + x.val from h, Nat.add_assoc]

-- Each document contributes one to N, its token count to total length, and
-- zero or one to df(t). A permutation permits arbitrary shard order but no
-- duplication or loss. Segment counts must faithfully describe their contents.
theorem partition_spec {α : Type} (measure : α → Nat) (docs : List α)
    (blocks : List (List α)) (entries : List U64)
    (cover : blocks.flatten.Perm docs)
    (correct : (entries.map fun x => x.val) = blocks.map (fun b => (b.map measure).sum)) :
    let n := (docs.map measure).sum
    (accumulate entries 0#u64).map (fun x => x.val) = if n < 2^64 then some n else none := by
  have sum : (blocks.map (fun b => (b.map measure).sum)).sum = (docs.map measure).sum := by
    rw [← (cover.map measure).sum_eq, List.map_flatten, List.sum_flatten, List.map_map]
    rfl
  rw [accumulate_spec, correct, sum]
  simp

-- The unchecked df accumulation is safe whenever the document count fits:
-- each list contains at most one posting per document, not one per occurrence.
theorem frequency_bound {α : Type} (contains : α → Bool) (docs : List α) :
    (docs.map (fun d => if contains d then 1 else 0 : α → Nat)).sum ≤ docs.length := by
  induction docs with
  | nil => simp
  | cons d ds ih => simp only [List.map_cons, List.sum_cons, List.length_cons]; split <;> omega

-- Decoding is total on wire inputs. Only an initial absolute ID may be zero;
-- every subsequent ID is strictly increasing and inside the segment.
theorem next_doc_spec (previous : Option U32) (gap docs : U32) :
    let n := (previous.map (fun p => p.val)).getD 0 + gap.val
    let valid := n < docs.val ∧ (previous = none ∨ 0 < gap.val)
    semantics.next_doc previous gap docs ⦃ out => match out with
      | none => ¬valid
      | some id => valid ∧ id.val = n ∧ ∀ p ∈ previous, p.val < id.val ⦄ := by
  cases previous with
  | none => simp [semantics.next_doc]; split <;> simp_all
  | some p =>
    have h : match U32.checked_add p gap with
        | some z => z.val = p.val + gap.val
        | none => 2^32 ≤ p.val + gap.val := by
      have h := UScalar.add_equiv p gap
      simp only [U32.checked_add, core.num.checked_add_UScalar, Option.ofResult]
      split at h <;> simp_all [UScalar.inBounds]
    by_cases zero : gap = 0#u32
    · simp [semantics.next_doc, zero]
    have positive : 0 < gap.val := by scalar_tac
    cases he : p.checked_add gap <;> simp [semantics.next_doc, zero, he] at h ⊢ <;>
      (try split_ifs) <;> simp_all
    scalar_tac

def accepts (op : semantics.Binary) (upper : Bool) (l r : Prop) : Prop :=
  match op with
  | .And => l ∧ r
  | .Or => l ∨ r
  | .Except => l ∧ (upper = true ∨ ¬r)

theorem combine_spec (op : semantics.Binary) (upper : Bool) (l r : U32) :
    semantics.combine op upper l r ⦃ mask => mask ≠ 0#u32 ↔ accepts op upper (l ≠ 0#u32) (r ≠ 0#u32) ⦄ := by
  cases op <;> cases upper <;> simp [semantics.combine, accepts] <;>
    (try split_ifs) <;> (try simp_all) <;> tauto

-- Local soundness of segment pruning, including nested exclusions.
theorem pruning_spec (op : semantics.Binary) (l r bl br : U32)
    (left : l ≠ 0#u32 → bl ≠ 0#u32) (right : r ≠ 0#u32 → br ≠ 0#u32) :
    semantics.combine op false l r ⦃ hit => semantics.combine op true bl br ⦃ possible =>
      hit ≠ 0#u32 → possible ≠ 0#u32 ⦄ ⦄ := by
  refine WP.spec_mono (combine_spec op false l r) ?_
  intro hit hh
  refine WP.spec_mono (combine_spec op true bl br) ?_
  intro possible hp
  rw [hh, hp]
  cases op <;> simp [accepts] at left right ⊢ <;> tauto

-- A restart is strictly forward and no earlier candidate can use this or a
-- later occurrence. Targets are mathematical sums even near the u32 boundary.
theorem align_spec (start offset position : U32) :
    semantics.align start offset position ⦃ out => match out with
      | .Read => position.val < start.val + offset.val
      | .Match => position.val = start.val + offset.val
      | .Restart next => start.val < next.val ∧ position.val = next.val + offset.val ∧
          ∀ n : Nat, n < next.val → n + offset.val < position.val ⦄ := by
  unfold semantics.align
  step*
  simp_all
  constructor
  · omega
  · intro n hn; omega

-- The base-128 wire model uses natural numbers for bytes. The suffix may
-- contain any following posting fields and must not be consumed.
private def encode : Nat → Nat → List Nat
  | 0, _ => []
  | k + 1, n => if n < 128 then [n] else (128 + n % 128) :: encode k (n / 128)

private def decode : Nat → List Nat → Option (Nat × List Nat)
  | 0, _ | _, [] => none
  | k + 1, b :: rest =>
    if b < 128 then some (b, rest)
    else if b < 256 then (decode k rest).map (fun (n, tail) => (b - 128 + 128 * n, tail))
    else none

private theorem decode_encode (k n : Nat) (tail : List Nat) (pos : 0 < k) (fits : n < 128^k) :
    decode k (encode k n ++ tail) = some (n, tail) := by
  induction k generalizing n with
  | zero => omega
  | succ k ih =>
    rw [encode]
    split
    · simp [decode, *]
    · rw [Nat.pow_succ] at fits
      have enough : 0 < k := by
        by_contra h
        have : k = 0 := by omega
        simp [this] at fits
        omega
      have recurse := ih (n / 128) enough (by omega)
      have lo : ¬128 + n % 128 < 128 := by omega
      have hi : 128 + n % 128 < 256 := by omega
      simp only [List.cons_append, decode, lo, hi, ite_true, ite_false, recurse, Option.map_some]
      congr 2
      omega

theorem varint_roundtrip (x : U32) (tail : List Nat) :
    decode 5 (encode 5 x.val ++ tail) = some (x.val, tail) := by
  refine decode_encode 5 x.val tail (by decide) ?_
  have bound : x.val < 2^32 := x.bv.isLt
  omega

-- Bridge the builder's absolute first ID and positive subsequent differences
-- to the extracted reader, for every representable ID in a sorted list.
theorem gap_roundtrip (previous : Option U32) (gap docs id : U32)
    (limit : id.val < docs.val) (sorted : ∀ p ∈ previous, p.val < id.val)
    (encoded : gap.val = id.val - (previous.map (fun p => p.val)).getD 0) :
    semantics.next_doc previous gap docs ⦃ out => out = some id ⦄ := by
  refine WP.spec_mono (next_doc_spec previous gap docs) ?_
  intro out h
  cases previous <;> cases out <;> simp_all <;> scalar_tac

#print axioms Omnipotent.Lexical.varint_roundtrip
#print axioms Omnipotent.Lexical.gap_roundtrip
#print axioms Omnipotent.Lexical.next_doc_spec
#print axioms Omnipotent.Lexical.combine_spec
#print axioms Omnipotent.Lexical.pruning_spec
#print axioms Omnipotent.Lexical.align_spec
#print axioms Omnipotent.Lexical.accumulate_spec
#print axioms Omnipotent.Lexical.partition_spec
#print axioms Omnipotent.Lexical.frequency_bound
end Omnipotent.Lexical
