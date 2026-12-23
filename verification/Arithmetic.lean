import Dot
import OmnipotentIndex.Funs
open Aeneas Aeneas.Std Result omnipotent_format.bundle
namespace Omnipotent

private theorem scale (x : I32) (bits : U8) (h : bits.val ≤ 14) :
    (do let i ← lift (core.convert.num.FromI64I32.from x)
        let sh ← 14#u8 - bits
        i <<< sh : Result I64) ⦃ r => r.val = x.val * 2^(14 - bits.val) ⦄ := by
  simp only [lift]
  step*
  simp [Int.shiftLeft_eq, *]
  apply Int.bmod_eq_of_le
  all_goals
    have hx : -2147483648 ≤ x.val ∧ x.val ≤ 2147483647 := by scalar_tac
    have hp : (2:Int)^(14 - bits.val) ≤ 16384 := by
      exact pow_le_pow_right₀ (by decide) (show 14 - bits.val ≤ 14 by omega)
    have hz : 0 ≤ (2:Int)^(14 - bits.val) := by positivity
    norm_num [I64.size, I64.numBits]
    nlinarith

theorem bias_spec (h : Header) (x : I32) (hb : h.center_bits.val ≤ 14) :
    h.bias x ⦃ r => r.val = x.val * 2^(14 - h.center_bits.val) ⦄ := scale x _ hb

theorem step_spec (h : Header) (x : I32) (hb : h.book_bits.val ≤ 14) :
    h.step x ⦃ r => r.val = x.val * 2^(14 - h.book_bits.val) ⦄ := scale x _ hb

private theorem quotient (x y : U64) :
    (core.option.Option.unwrap_or (U64.checked_div x y) 0#u64).val = x.val / y.val := by
  by_cases h : y.bv = 0
  · have hy : y.val = 0 := congrArg BitVec.toNat h
    simp [U64.checked_div, core.num.checked_div_UScalar, Option.ofResult, UScalar.div,
      core.option.Option.unwrap_or, h, hy]
  · have hn : (y.bv != 0) = true := by exact bne_iff_ne.mpr h
    simp only [U64.checked_div, core.num.checked_div_UScalar, UScalar.div, hn, ite_true]
    exact BitVec.toNat_udiv (x := x.bv) (y := y.bv)

theorem inverse_norm_spec (v : Bytes 256#usize) :
    inverse_norm v ⦃ r => r.val = Nat.sqrt (2^60 / (dotPrefix v v 256).toNat) ⦄ := by
  unfold inverse_norm
  step with dot_spec as ⟨d, hd, dlo, dhi⟩
  have hp : 0 ≤ d.val := by
    rw [hd]; unfold dotPrefix; exact Finset.sum_nonneg fun _ _ => mul_self_nonneg _
  have hc : (IScalar.hcast .U64 d).val = d.val.toNat := by
    rw [IScalar.hcast_val_eq, Int.emod_eq_of_lt hp (by change d.val < (18446744073709551616 : Int); omega)]
  simp only [lift, core.num.U64.isqrt]
  step*
  have hi : i1.val = 2^60 := i1_post.trans (by norm_num [Nat.shiftLeft_eq, U64.size, U64.numBits])
  rw [UScalar.cast_val_mod_pow_of_inBounds_eq]
  · simp [quotient, hi, hc, hd]
  · simp only [UScalar.ofNatCore_val_eq, quotient, hi]
    apply Nat.sqrt_lt.mpr
    exact lt_of_le_of_lt (Nat.div_le_self _ _) (by decide)

-- The largest eight-term product is 8 * 128². The symmetric quantizer
-- needs at most ceil(131072 / 127) = 1033 units per code.
abbrev LutStep (k : Int) : Prop := 1 ≤ k ∧ k ≤ 1033

theorem lut_step_spec (peak : I32) (hp : 0 ≤ peak.val) (hm : peak.val ≤ 131072) :
    lut_step peak ⦃ r => LutStep r.val ∧ peak.val ≤ 127 * r.val ∧
      (r.val = 1 ∨ 127 * (r.val - 1) < peak.val) ⦄ := by
  unfold lut_step LutStep
  step*
  rw [Int.tdiv_eq_ediv_of_nonneg (by omega)] at i1_post
  simp [core.cmp.impls.OrdI32.max]
  split <;> scalar_tac

theorem normalized_score_spec (d : I32) (w : U32) :
    normalized_score d w ⦃ r => r.val = d.val * w.val ∧ -9223372036854775808 < r.val ⦄ := by
  unfold normalized_score
  have hd : -2147483648 ≤ d.val ∧ d.val ≤ 2147483647 := by scalar_tac
  have hw : 0 ≤ (w.val : Int) ∧ (w.val : Int) ≤ 4294967295 := by scalar_tac
  have hb : -9223372036854775808 < d.val * w.val ∧ d.val * w.val ≤ 9223372036854775807 := by
    constructor <;> nlinarith
  simp only [lift, I64.Insts.CoreConvertFromU32.from]
  step*

-- Keep the unscaled step witness: a bound on the product alone would not
-- justify the much smaller odd divisor used by the streaming cutoff.
structure ValidParams (bias step : Int) : Prop where
  bias_bound : |bias| ≤ 4194304 * 2^14
  factor : ∃ raw : Int, ∃ shift : Nat, LutStep raw ∧ shift ≤ 14 ∧ step = raw * 2^shift

theorem scaled_bounds (p k : Int) (i j : Nat) (hp : |p| ≤ 4194304) (hk : LutStep k) :
    ValidParams (p * 2^(14-i)) (k * 2^(14-j)) := by
  refine ⟨?_, k, 14-j, hk, by omega, rfl⟩
  rw [abs_mul, abs_of_pos (show (2:Int)^(14-i) > 0 by positivity)]
  exact mul_le_mul hp (pow_le_pow_right₀ (by decide) (by omega)) (by positivity) (by decide)

theorem ValidParams.step_bound {b k : Int} (h : ValidParams b k) : 1 ≤ k ∧ k ≤ 1033 * 2^14 := by
  obtain ⟨raw, shift, hr, hs, rfl⟩ := h.factor
  exact ⟨one_le_mul_of_one_le_of_one_le hr.1 (one_le_pow₀ (by decide)),
    mul_le_mul hr.2 (pow_le_pow_right₀ (by decide) hs) (by positivity) (by decide)⟩

abbrev scoreLimit : Int := (4194304 + 4096 * 1033) * 2^14

private theorem score_terms {b k s : Int} (h : ValidParams b k) (hs : |s| ≤ 4096) :
    |s * k| ≤ 4096 * (1033 * 2^14) ∧ |b + s * k| ≤ scoreLimit := by
  have hk := h.step_bound
  have hm : |s * k| ≤ 4096 * (1033 * 2^14) := by
    rw [abs_mul, abs_of_pos (show 0 < k by omega)]
    exact mul_le_mul hs hk.2 (by omega) (by decide)
  exact ⟨hm, (abs_add_le _ _).trans (add_le_add h.bias_bound hm)⟩

theorem candidate_score_spec (b : I64) (s : I32) (k : I64)
    (h : ValidParams b.val k.val) (hs : |s.val| ≤ 4096) :
    candidate_score b s k ⦃ r => r.val = b.val + s.val * k.val ∧ |r.val| ≤ scoreLimit ⦄ := by
  obtain ⟨hm, hb⟩ := score_terms h hs
  rw [abs_le] at hm hb
  unfold scoreLimit at hb ⊢
  unfold candidate_score
  simp only [lift]
  step*
  rw [abs_le]
  scalar_tac

-- Applies to every prefix, including partial sums inside the unrolled scan.
theorem lut_sum_bound (xs : List I8) (h : xs.length ≤ 32) :
    |(xs.map (fun x => x.val)).sum| ≤ 4096 := by
  have aux (ys : List I8) : |(ys.map (fun x => x.val)).sum| ≤ 128 * (ys.length : Int) := by
    induction ys with
    | nil => simp
    | cons x ys ih =>
      simp only [List.map_cons, List.sum_cons, List.length_cons, Nat.cast_add, Nat.cast_one]
      have hx : |x.val| ≤ 128 := by rw [abs_le]; scalar_tac
      exact le_trans (abs_add_le _ _) (by omega)
  have := aux xs
  omega

open omnipotent_index.search

theorem negative_score_spec (b k : I64) (s : I32)
    (h : ValidParams b.val k.val) (hs : |s.val| ≤ 4096) :
    negative_score b k s ⦃ r => r.val = -(b.val + k.val * s.val) ∧ |r.val| ≤ scoreLimit ⦄ := by
  obtain ⟨hm, hb⟩ := score_terms h hs
  rw [abs_le, mul_comm s.val] at hm hb
  unfold scoreLimit at hb ⊢
  unfold negative_score
  simp only [lift]
  step*
  rw [abs_le]
  scalar_tac

theorem cutoff_delta_spec (neg b : I64) (shift : U32)
    (hn : |neg.val| ≤ scoreLimit) (hb : |b.val| ≤ 4194304 * 2^14) (hs : shift.val < 64) :
    cutoff_delta neg b shift ⦃ r => r.val = (-neg.val - b.val) >>> shift.val ⦄ := by
  unfold scoreLimit at hn
  rw [abs_le] at hn hb
  unfold cutoff_delta
  step*

-- The rounding numerator fits i32 and Euclidean division fits i8.
theorem lut_entry_bounds (v k : Int) (hv : |v| ≤ 131072) (hk : LutStep k)
    (hc : |v| ≤ 127 * k) :
    |v + k / 2| < 2^31 ∧ -127 ≤ (v + k / 2) / k ∧ (v + k / 2) / k ≤ 127 := by
  unfold LutStep at hk
  rw [abs_le] at hv hc
  rw [abs_lt, Int.le_ediv_iff_mul_le hk.1, Int.ediv_le_iff_le_mul hk.1]
  omega

#print axioms lut_entry_bounds
#print axioms dot_spec
#print axioms sub_dot_spec
#print axioms bias_spec
#print axioms step_spec
#print axioms inverse_norm_spec
#print axioms lut_step_spec
#print axioms normalized_score_spec
#print axioms candidate_score_spec
#print axioms scaled_bounds
#print axioms lut_sum_bound
#print axioms negative_score_spec
#print axioms cutoff_delta_spec

end Omnipotent
