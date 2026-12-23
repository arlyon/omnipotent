import Lut
open Aeneas Aeneas.Std Result omnipotent_index.search
namespace Omnipotent

-- Counting trailing zeros removes at least the Q14 power of two. Thus the
-- remaining divisor is no larger than the original (unscaled) LUT step.
theorem ValidParams.cutoff_bounds {bias : Int} {k : I64} (h : ValidParams bias k.val) :
    let s := k.bv.ctz.toNat
    let d := k.val >>> s
    s < 64 ∧ LutStep d ∧ k.val = d * 2^s := by
  have limits := h.step_bound
  have hmsb : k.bv.msb = false := by
    rw [BitVec.msb_eq_toInt, decide_eq_false_iff_not]
    change ¬k.val < 0
    omega
  have hnat : k.val = (k.bv.toNat : Int) := BitVec.toInt_eq_toNat_of_msb hmsb
  have hnz : k.bv ≠ 0#64 := by intro e; rw [e] at hnat; simp at hnat; omega
  let s := k.bv.ctz.toNat
  have hdiv : 2^s ∣ k.bv.toNat := by
    apply Nat.dvd_iff_mod_eq_zero.mpr
    apply Nat.eq_of_testBit_eq
    intro i
    rw [Nat.testBit_mod_two_pow, BitVec.testBit_toNat]
    by_cases hi : i < s
    · simp [BitVec.getLsbD_false_of_lt_ctz (x := k.bv) hi]
    · simp [hi]
  have hpow := BitVec.two_pow_ctz_le_toNat_of_ne_zero hnz
  obtain ⟨raw, j, hr, _, he⟩ := h.factor
  have he' : k.bv.toNat = 2^j * raw.toNat := by
    rw [hnat, mul_comm] at he
    have : (raw.toNat : Int) = raw := Int.toNat_of_nonneg (by have := hr.1; omega)
    exact_mod_cast (show (k.bv.toNat : Int) = 2^j * (raw.toNat : Int) by rw [this]; exact he)
  have hj : j ≤ s := by
    have hbit : k.bv.toNat.testBit s = true := BitVec.getLsbD_true_ctz_of_ne_zero hnz
    rw [he', Nat.testBit_two_pow_mul] at hbit
    exact of_decide_eq_true (Bool.and_eq_true_iff.mp hbit).1
  have hd : k.bv.toNat / 2^s ≤ 1033 := by
    apply Nat.div_le_of_le_mul
    rw [he']
    exact Nat.mul_le_mul (Nat.pow_le_pow_right (by decide) hj) (by have := hr.2; omega)
  have hl : 1 ≤ k.bv.toNat / 2^s := Nat.div_pos hpow (by positivity)
  have hs : s < 64 := by
    have : 2^s < (2:Nat)^64 := lt_of_le_of_lt hpow k.bv.isLt
    exact (pow_lt_pow_iff_right₀ (by decide : (1:Nat) < 2)).mp this
  dsimp only
  rw [hnat, Int.shiftRight_eq_div_pow, ← Int.natCast_ediv]
  refine ⟨hs, ⟨by exact_mod_cast hl, by exact_mod_cast hd⟩, ?_⟩
  exact_mod_cast (Nat.div_mul_cancel hdiv).symm

-- Mathematical interpretation of clamp, narrowing and div_euclid in score().
def clamp32 (x : Int) := max (-2^31) (min (2^31-1) x)

private theorem clamp_spec (x d sum : Int) (hd : LutStep d) (hs : |sum| ≤ 4096) :
    -2^31 ≤ clamp32 x / d ∧ clamp32 x / d < 2^31 ∧
    (clamp32 x / d < sum ↔ x < sum * d) := by
  have pos : 0 < d := hd.1
  have hi := hd.2
  have hprod : |sum * d| ≤ 4096 * 1033 := by
    rw [abs_mul, abs_of_pos pos]
    exact mul_le_mul hs hi (by omega) (by decide)
  rw [abs_le] at hprod
  rw [Int.le_ediv_iff_mul_le pos, Int.ediv_lt_iff_lt_mul pos, Int.ediv_lt_iff_lt_mul pos]
  unfold clamp32
  omega

theorem parts_spec (b k : I64) (params : ValidParams b.val k.val) :
    cutoff_parts k ⦃ shift divisor => shift.val = k.bv.ctz.toNat ∧
      divisor.val = k.val >>> shift.val ∧ LutStep divisor.val ⦄ := by
  obtain ⟨hlt, hd, _⟩ := params.cutoff_bounds
  let s : U32 := ⟨BitVec.ofNat 32 k.bv.ctz.toNat⟩
  have eq : s.val = k.bv.ctz.toNat := Nat.mod_eq_of_lt (by change _ < 4294967296; omega)
  rw [← eq] at hd hlt
  unfold cutoff_parts
  rw [show core.num.I64.trailing_zeros k = ok s by rfl]
  simp [lift]
  step as ⟨d, he⟩
  have small : LutStep d.val := he.symm ▸ hd
  unfold LutStep at small
  have narrow := IScalar.val_mod_pow_inBounds .I32 d (by norm_num; omega) (by norm_num; omega)
  simp [narrow, he, eq] at *
  exact hd

private theorem clamp_rust (x : I64) :
    core.cmp.impls.OrdI64.clamp x (IScalar.cast .I64 core.num.I32.MIN)
      (IScalar.cast .I64 core.num.I32.MAX) ⦃ r => r.val = clamp32 x.val ⦄ := by
  unfold core.cmp.impls.OrdI64.clamp IScalar.clamp
  unfold clamp32
  have lo : (IScalar.cast .I64 core.num.I32.MIN).val = -2147483648 := by decide
  have hi : (IScalar.cast .I64 core.num.I32.MAX).val = 2147483647 := by decide
  step* <;> simp only [lo, hi] at * <;> omega

-- One cutoff for all rows up to the next heap update. None means not full.
theorem cutoff_spec (neg : Option I64) (b k : I64) (shift : U32) (d : I32)
    (params : ValidParams b.val k.val) (hn : ∀ n ∈ neg, |n.val| ≤ scoreLimit)
    (eq : shift.val = k.bv.ctz.toNat) (div : d.val = k.val >>> shift.val) :
    threshold neg b shift d ⦃ limit => ∀ sum : Int, |sum| ≤ 4096 →
      (limit.val < sum ↔ ∀ n ∈ neg, -(b.val + k.val * sum) < n.val) ⦄ := by
  cases neg with
  | none =>
    simp [threshold]
    intro s h
    change -2147483648 < s
    rw [abs_le] at h; omega
  | some n =>
    obtain ⟨hlt, hd, he⟩ := params.cutoff_bounds
    rw [← eq, ← div] at hd he
    simp only [threshold, lift]
    step with cutoff_delta_spec n b shift (hn n rfl) params.bias_bound (eq.symm ▸ hlt) as ⟨delta, hdelta⟩
    step with clamp_rust as ⟨x, hx⟩
    have hcast := IScalar.val_mod_pow_inBounds .I32 x
      (by rw [hx]; unfold clamp32; norm_num) (by rw [hx]; unfold clamp32; norm_num)
    rw [core.num.I32.div_euclid, ite_eq_left (show 0 < d.val from hd.1)]
    obtain ⟨lo, hi, _⟩ := clamp_spec delta.val _ 0 hd (by decide)
    refine WP.spec_mono (mk_spec _ (by rw [hcast, hx]; exact ⟨lo, hi⟩)) ?_
    intro limit hl sum hs
    simp only [Option.mem_def, Option.some.injEq, forall_eq']
    rw [hl, hcast, hx, (clamp_spec delta.val _ sum hd hs).2.2, hdelta,
      Int.shiftRight_eq_div_pow, Int.ediv_lt_iff_lt_mul (by positivity)]
    push_cast
    rw [mul_assoc, ← he, mul_comm sum]
    omega

#print axioms parts_spec

#print axioms ValidParams.cutoff_bounds
#print axioms cutoff_spec
end Omnipotent
