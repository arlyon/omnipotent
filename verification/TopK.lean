import Cutoff
import Scoring

open Aeneas Aeneas.Std Result omnipotent_index
namespace Omnipotent

-- Smaller keys rank first. Candidate rows use projection = 0; the derived
-- Rust comparator also handles routing ranks, so check all four fields.
abbrev RankKey := Int ×ₗ Nat ×ₗ Nat ×ₗ Int

def rankKey (r : Rank) : RankKey :=
  toLex (r.negative.val, toLex (r.slot.val, toLex (r.id.val, r.projection.val)))

theorem rank_cmp_spec (x y : Rank) :
    Rank.Insts.CoreCmpOrd.cmp x y ⦃ o => o = compare (rankKey x) (rankKey y) ⦄ := by
  simp [Rank.Insts.CoreCmpOrd.cmp, lift, core.cmp.impls.OrdI64.cmp,
    core.cmp.impls.OrdU16.cmp, core.cmp.impls.OrdU32.cmp, core.cmp.impls.OrdI32.cmp]
  repeat' split
  all_goals rw [WP.spec_ok]; symm
  case h_2 => cases h : compare x.projection.val y.projection.val <;>
    simp [rankKey, Prod.Lex.lt_iff, compare_lt_iff_lt, compare_eq_iff_eq, compare_gt_iff_gt] at * <;> grind
  all_goals
    simp [rankKey, Prod.Lex.lt_iff, compare_lt_iff_lt, compare_gt_iff_gt] at *
    grind

-- Rounding alone cannot reverse candidates separated by more than the sum
-- of their respective error budgets, including across differently scaled shards.
theorem ranking_stable (x y : Rank) (exactA exactB stepA stepB : Int)
    (ha : |exactA + x.negative.val| ≤ 16 * stepA) (hb : |exactB + y.negative.val| ≤ 16 * stepB)
    (gap : 16 * (stepA + stepB) < exactA - exactB) :
    Rank.Insts.CoreCmpOrd.cmp x y ⦃ o => o = .lt ⦄ := by
  rw [abs_le] at ha hb
  refine WP.spec_mono (rank_cmp_spec x y) ?_
  intro o ho
  rw [ho, compare_lt_iff_lt, Prod.Lex.lt_iff]
  exact Or.inl (show x.negative.val < y.negative.val by omega)

-- A score-only cutoff is sound only if ties cannot improve the full rank.
-- Each worker scans strictly increasing (slot, row); merging uses full keys.
def Later (b : search.Batch) (i : Usize) (w : Rank) :=
  w.slot.val < b.slot.val ∨ (w.slot.val = b.slot.val ∧ w.id.val < b.first.val + i.val)

def Decision (best : RankKey) (worst result : Option Rank) : Prop :=
  let wins := ∀ w ∈ worst, best < rankKey w
  match result with
  | none => ¬wins
  | some r => wins ∧ rankKey r = best ∧ |r.negative.val| ≤ scoreLimit

def pageKey (b : search.Batch) (lut : Table I8) (i : Nat) (code : Code) : RankKey :=
  let score := b.bias.val + b.step.val * lookupSum lut code
  toLex (-score, toLex (b.slot.val, toLex (b.first.val + i, (0 : Int))))

def Ready (b : search.Batch) (lut : Table I8) (worst : Option Rank) (limit : I32) : Prop :=
  ∀ (code : Code) (i : Usize), b.first.val + i.val < 2^32 → (∀ w ∈ worst, Later b i w) →
    search.lookup_sum lut code ⦃ s => search.candidate b i s limit ⦃ result =>
      Decision (pageKey b lut i.val code) worst result ⦄ ⦄

def Prepared (b : search.Batch) (lut : Table I8) (shift : U32) (divisor : I32) : Prop :=
  ∀ worst : Option Rank, (∀ w ∈ worst, |w.negative.val| ≤ scoreLimit) →
    search.threshold (worst.map Rank.negative) b.bias shift divisor ⦃ limit => Ready b lut worst limit ⦄

-- Decompose once per batch, refresh the threshold only when the heap changes.
theorem cutoff_rank_spec (b : search.Batch) (lut : Table I8) (params : ValidParams b.bias.val b.step.val) :
    search.cutoff_parts b.step ⦃ shift divisor => Prepared b lut shift divisor ⦄ := by
  refine WP.spec_mono (parts_spec _ _ params) ?_
  rintro ⟨shift,d⟩ ⟨eq,div,_⟩ worst bounded
  have hn : ∀ n ∈ worst.map Rank.negative, |n.val| ≤ scoreLimit := by
    cases worst <;> simp_all
  refine WP.spec_mono (cutoff_spec _ _ _ _ _ params hn eq div) ?_
  intro limit accepts code i fit later
  refine WP.spec_mono (lookup_sum_spec lut code) ?_
  rintro s ⟨hs, small⟩
  have wins := accepts s.val small
  have iff : limit.val < s.val ↔ ∀ w ∈ worst,
      toLex (-(b.bias.val + b.step.val * lookupSum lut code),
        toLex (b.slot.val, toLex (b.first.val + i.val, (0 : Int)))) < rankKey w := by
    rw [wins, hs]
    cases worst <;> simp [Later, rankKey, Prod.Lex.lt_iff] at later ⊢; omega
  unfold search.candidate
  split
  · rename_i yes
    step with negative_score_spec _ _ _ params small as ⟨neg, score, bound⟩
    have hi : i.val < 2^UScalarTy.U32.numBits := by norm_num; omega
    have cast := UScalar.cast_val_mod_pow_of_inBounds_eq .U32 i hi
    simp only [lift]
    step as ⟨id, hid⟩
    refine ⟨iff.mp yes, ?_, bound⟩
    simp only [rankKey, pageKey, score, hs, hid, cast]; rfl
  · rw [WP.spec_ok]
    exact fun h => by have := iff.mpr h; scalar_tac

namespace Shortlist
open List
variable {α : Type} [LinearOrder α]

-- Independent reference: sort the complete multiset, then truncate.
def top (k : Nat) (xs : List α) := (xs.insertionSort (· ≤ ·)).take k

theorem permuted (k : Nat) {xs ys : List α} (h : xs.Perm ys) : top k xs = top k ys := by
  unfold top
  congr 1
  exact List.Perm.eq_of_pairwise (fun _ _ _ _ => le_antisymm)
    (pairwise_insertionSort _ _) (pairwise_insertionSort _ _)
    ((perm_insertionSort _ xs).trans (h.trans (perm_insertionSort _ ys).symm))

theorem size (k : Nat) (xs : List α) : (top k xs).length = min k xs.length := by
  simp [top]

-- Neither invented candidates nor extra copies of an existing candidate.
theorem provenance (k : Nat) (xs : List α) : (top k xs).Subperm xs :=
  (take_sublist k _).subperm.trans (perm_insertionSort _ xs).subperm

theorem sorted (k : Nat) (xs : List α) : (top k xs).Pairwise (· ≤ ·) :=
  (pairwise_insertionSort _ xs).take

private theorem insert_take (k : Nat) (x : α) (xs : List α) :
    (orderedInsert (· ≤ ·) x (xs.take k)).take k = (orderedInsert (· ≤ ·) x xs).take k := by
  induction xs generalizing k with
  | nil => simp
  | cons y ys ih =>
    cases k with
    | zero => simp
    | succ k =>
      rw [take_succ_cons, orderedInsert_cons, orderedInsert_cons]
      split
      · cases k <;> simp [take_take]
      · simp only [take_succ_cons, ih]

private theorem push (k : Nat) (x : α) (xs : List α) :
    top k (x :: xs) = (orderedInsert (· ≤ ·) x (top k xs)).take k := by
  simp only [top, insertionSort_cons, insert_take]

private theorem top_append (k : Nat) (xs ys : List α) :
    top k (xs ++ top k ys) = top k (xs ++ ys) := by
  induction xs with
  | nil =>
    simp only [nil_append]
    unfold top at *
    rw [((pairwise_insertionSort (· ≤ ·) ys).take).insertionSort_eq, take_take, min_self]
  | cons x xs ih => simp only [cons_append, push, ih]

theorem merge (k : Nat) (xs ys : List α) :
    top k (top k xs ++ top k ys) = top k (xs ++ ys) := by
  rw [top_append, permuted k (perm_append_comm (l₁ := top k xs)), top_append,
    permuted k (perm_append_comm (l₁ := ys))]

-- Model a max-heap by the sorted view of its contents, never by its physical
-- iteration order. Pushing, replacing the worst, and rejecting are distinct.
def offer (k : Nat) (held : List α) (x : α) : List α :=
  if held.length < k then orderedInsert (· ≤ ·) x held
  else match held.getLast? with
    | none => held
    | some worst => if x < worst then orderedInsert (· ≤ ·) x held.dropLast else held

private theorem full (xs : List α) (w x : α) (h : (xs ++ [w]).Pairwise (· ≤ ·)) :
    offer (xs.length + 1) (xs ++ [w]) x = top (xs.length + 1) (x :: (xs ++ [w])) := by
  have order := (pairwise_append.mp h).2.2
  simp only [offer, length_append, length_singleton, lt_self_iff_false, ↓reduceIte,
    getLast?_concat, dropLast_concat]
  split
  · rename_i hx
    let ys := orderedInsert (· ≤ ·) x xs
    have hy : ys.Pairwise (· ≤ ·) := (pairwise_append.mp h).1.orderedInsert x
    have hw : (ys ++ [w]).Pairwise (· ≤ ·) := by
      refine pairwise_append.mpr ⟨hy, by simp, ?_⟩
      intro a ha b hb
      obtain rfl := mem_singleton.mp hb
      have hm := (perm_orderedInsert (· ≤ ·) x xs).mem_iff.mp ha
      rcases mem_cons.mp hm with rfl | hmem
      · exact hx.le
      · exact order a hmem b hb
    have p : (ys ++ [w]).Perm (x :: (xs ++ [w])) :=
      (perm_orderedInsert (· ≤ ·) x xs).append_right [w]
    rw [← permuted _ p, top, hw.insertionSort_eq]
    have hl : ys.length = xs.length + 1 := orderedInsert_length _ _ _
    rw [← hl, take_left]
  · rename_i hx
    have hs : ((xs ++ [w]) ++ [x]).Pairwise (· ≤ ·) := by
      refine pairwise_append.mpr ⟨h, by simp, ?_⟩
      intro a ha b hb
      obtain rfl := mem_singleton.mp hb
      apply le_trans _ (le_of_not_gt hx)
      rcases mem_append.mp ha with hmem | he
      · exact order a hmem w (by simp)
      · exact le_of_eq (mem_singleton.mp he)
    rw [← permuted _ (perm_append_singleton x (xs ++ [w])), top, hs.insertionSort_eq]
    simpa using (take_left (l₁ := xs ++ [w]) (l₂ := [x])).symm

-- Connect the full-heap decision to the comparator generated by #[derive(Ord)].
theorem replace_spec (better : List RankKey) (worst item : Rank)
    (hs : (better ++ [rankKey worst]).Pairwise (· ≤ ·)) :
    Rank.Insts.CoreCmpOrd.cmp item worst ⦃ o =>
      (if o = .lt then orderedInsert (· ≤ ·) (rankKey item) better else better ++ [rankKey worst]) =
        top (better.length + 1) (rankKey item :: (better ++ [rankKey worst])) ⦄ := by
  refine WP.spec_mono (rank_cmp_spec item worst) ?_
  intro o ho
  rw [← full _ _ _ hs, ho]
  simp [offer, compare_lt_iff_lt]

theorem offer_spec (k : Nat) (xs : List α) (x : α) :
    offer k (top k xs) x = top k (x :: xs) := by
  by_cases lt : (top k xs).length < k
  · rw [offer, ite_eq_left lt, push, take_of_length_le (by rw [orderedInsert_length]; omega)]
  have bound := size k xs
  have hs := sorted k xs
  rw [← show top k (x :: top k xs) = top k (x :: xs) from top_append k [x] xs]
  generalize top k xs = kept at *
  cases kept using List.reverseRecOn with
  | nil =>
    have : k = 0 := by simp at lt; omega
    simp [this, offer, top]
  | append_singleton ys w =>
    simp only [length_append, length_singleton] at lt bound
    have hk : k = ys.length + 1 := by omega
    rw [hk]
    exact full ys w x hs

theorem scan (k : Nat) (xs ys : List α) :
    ys.foldl (offer k) (top k xs) = top k (xs ++ ys) := by
  induction ys generalizing xs with
  | nil => simp
  | cons x ys ih =>
    rw [foldl_cons, offer_spec, ih]
    exact permuted k perm_middle.symm

theorem worker_merge (k : Nat) (xs ys worker : List α) (hw : worker.Perm (top k ys)) :
    worker.foldl (offer k) (top k xs) = top k (xs ++ ys) := by
  rw [scan, permuted k (hw.append_left xs), top_append]

end Shortlist

#print axioms rank_cmp_spec
#print axioms ranking_stable
#print axioms cutoff_rank_spec
#print axioms Shortlist.permuted
#print axioms Shortlist.size
#print axioms Shortlist.provenance
#print axioms Shortlist.replace_spec
#print axioms Shortlist.merge
#print axioms Shortlist.offer_spec
#print axioms Shortlist.scan
#print axioms Shortlist.worker_merge
end Omnipotent
