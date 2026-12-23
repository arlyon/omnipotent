import Layout
import Lut

open Aeneas Aeneas.Std Result omnipotent_format.bundle omnipotent_index.search
namespace Omnipotent

-- One codeword index per subvector, as in the stored [u8; 32].
abbrev Code := Aeneas.Std.Array U8 32#usize

def column (code : Code) (i : Nat) : Fin 256 := ⟨code[i]!.val, code[i]!.bv.isLt⟩

def lookupSum (lut : Table I8) (code : Code) : Int :=
  ∑ i ∈ Finset.range 32, (lut[i]!)[(column code i).val]!.val

private theorem lookup_loop (lut : Table I8) (code : Code) (s : I32) (i : Usize)
    (hi : i.val ≤ 16)
    (hs : s.val = (∑ j ∈ Finset.range i.val, (lut[j]!)[(column code j).val]!.val) +
      (∑ j ∈ Finset.range i.val, (lut[16+j]!)[(column code (16+j)).val]!.val))
    (bound : |s.val| ≤ 256 * (i.val : Int)) :
    lookup_sum_loop lut code s i ⦃ r => r.val = lookupSum lut code ∧ |r.val| ≤ 4096 ⦄ := by
  rw [lookup_sum_loop]
  split
  · step with read_at as ⟨c, hc⟩
    simp only [lift]
    have cast := UScalar.cast_val_mod_pow_greater_numBits_eq .Usize c (by cases System.Platform.numBits_eq <;> simp [*])
    have small : c.val < 256 := c.bv.isLt
    step with read_at as ⟨row, hr⟩
    step with read_at as ⟨x, hx⟩
    rw [abs_le] at bound
    step as ⟨s1, h1⟩
    step as ⟨j, hj⟩
    step
    step with read_at as ⟨c', hc'⟩
    have cast' := UScalar.cast_val_mod_pow_greater_numBits_eq .Usize c' (by cases System.Platform.numBits_eq <;> simp [*])
    have small' : c'.val < 256 := c'.bv.isLt
    step with read_at as ⟨row', hr'⟩
    step with read_at as ⟨y, hy⟩
    step*
    · rw [sum2_post, h1, i10_post, Finset.sum_range_succ, Finset.sum_range_succ, hs]
      rw [hx, cast, hc, hr, hy, cast', hc', hr', hj, Nat.add_comm i.val 16]
      simp only [column, core.convert.num.FromI32I8.from_val_eq]
      ring
    · rw [abs_le]; scalar_tac
  · have eq : i.val = 16 := by scalar_tac
    rw [eq, ← Finset.sum_range_add] at hs
    simpa [eq, lookupSum] using And.intro hs bound
termination_by 16 - i.val
decreasing_by scalar_tac

theorem lookup_sum_spec (lut : Table I8) (code : Code) :
    lookup_sum lut code ⦃ r => r.val = lookupSum lut code ∧ |r.val| ≤ 4096 ⦄ :=
  lookup_loop lut code _ _ (by simp) (by simp) (by simp)

-- A mathematical reference in Q14, before rounding any LUT entries.
def exactQ14 (h : Header) (q center : Query) (books : Books) (code : Code) : Int :=
  dotPrefix q center 256 * 2^(14 - h.center_bits.val) +
    (∑ i ∈ Finset.range 32, exactEntry q books i (column code i).val) * 2^(14 - h.book_bits.val)

-- Use the production accumulator, not an existential witness for the sum.
def Scores (lut : Table I8) (code : Code) (b k : I64) (reference : Int) : Prop :=
  lookup_sum lut code ⦃ s => s.val = lookupSum lut code ∧
    (candidate_score b s k ⦃ pos => negative_score b k s ⦃ neg =>
      pos.val = b.val + lookupSum lut code * k.val ∧ neg.val = -pos.val ∧
      |pos.val| ≤ scoreLimit ∧ |reference - pos.val| ≤ 16 * k.val ⦄ ⦄) ⦄

private theorem score_pair (lut : Table I8) (code : Code) (b k : I64) (reference : Int)
    (hp : ValidParams b.val k.val)
    (he : |reference - (b.val + lookupSum lut code * k.val)| ≤ 16 * k.val) :
    Scores lut code b k reference := by
  refine WP.spec_mono (lookup_sum_spec lut code) ?_
  rintro s ⟨hs, hb⟩
  refine ⟨hs, WP.spec_mono (candidate_score_spec b s k hp hb) ?_⟩
  rintro pos ⟨hpos, hbound⟩
  refine WP.spec_mono (negative_score_spec b k s hp hb) ?_
  rintro neg ⟨hneg, _⟩
  rw [hs] at hpos hneg
  exact ⟨hpos, by rw [hpos, hneg, mul_comm k.val], hbound, by rw [hpos]; exact he⟩

-- Compose the extracted kernels. No bound on the projection, scale, score or
-- lookup sum is a premise: all follow from validation and LUT construction.
theorem scoring_spec (h : Header) (q center : Query) (books : Books) (lut : Table I8) (t : Table I32) :
    h.validate ⦃ result => match result with
      | .Err _ => ¬ Layout.Valid h
      | .Ok header => prepare_lut q books lut t ⦃ raw out scratch =>
          ValidLut q books raw out scratch ∧
          (dot q center ⦃ projection => header.bias projection ⦃ b => header.step raw ⦃ k =>
            ValidParams b.val k.val ∧ ∀ code, Scores out code b k (exactQ14 h q center books code)
          ⦄ ⦄ ⦄) ⦄ ⦄ := by
  refine WP.spec_mono (Layout.validate_spec h) ?_
  intro result hr
  cases result with
  | Err e => cases e <;> simp_all [Layout.Valid]
  | Ok header =>
    obtain ⟨eq, _, _, hc, hw, _⟩ := hr
    subst header
    refine WP.spec_mono (prepare_lut_spec q books lut t) ?_
    rintro ⟨raw, out, scratch⟩ table
    refine ⟨table, WP.spec_mono (dot_spec q center) ?_⟩
    rintro p ⟨hd, lo, hi⟩
    refine WP.spec_mono (bias_spec h p hc) ?_
    intro b hb
    refine WP.spec_mono (step_spec h raw hw) ?_
    intro k hk
    have hp : ValidParams b.val k.val := by
      rw [hb, hk]
      exact scaled_bounds _ _ _ _ (abs_le.mpr ⟨lo, hi⟩) table.scale
    refine ⟨hp, fun code => score_pair out code b k _ hp ?_⟩
    let factor := (2:Int)^(14 - h.book_bits.val)
    have hpos : 0 ≤ factor := by unfold factor; positivity
    have he := mul_le_mul_of_nonneg_right (table.score_error (column code)) hpos
    rw [← abs_of_nonneg hpos, ← abs_mul, abs_of_nonneg hpos] at he
    rw [hb, hk, hd]
    unfold exactQ14 lookupSum
    unfold factor at he
    convert he using 1 <;> ring_nf

theorem unscaled_spec (first : U32) :
    Batch.unscaled first ⦃ batch => batch.first = first ∧ batch.slot.val = 0 ∧
      batch.bias.val = 0 ∧ batch.step.val = 1 ∧ ValidParams batch.bias.val batch.step.val ⦄ := by
  simp [Batch.unscaled]
  exact ⟨by norm_num, 1, 0, by decide, by decide, by norm_num⟩

#print axioms lookup_sum_spec
#print axioms unscaled_spec
#print axioms scoring_spec
end Omnipotent
