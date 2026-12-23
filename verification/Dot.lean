import OmnipotentFormat.Funs

open Aeneas Aeneas.Std Result omnipotent_format.bundle

namespace Omnipotent

abbrev Bytes (n : Usize) := Aeneas.Std.Array I8 n

def dotPrefix {n : Usize} (a b : Bytes n) (k : Nat) : Int :=
  ∑ j ∈ Finset.range k, a.val[j]!.val * b.val[j]!.val

private theorem product_bound (x y : I8) :
    -16384 ≤ x.val * y.val ∧ x.val * y.val ≤ 16384 := by
  have hx : -128 ≤ x.val ∧ x.val ≤ 127 := by scalar_tac
  have hy : -128 ≤ y.val ∧ y.val ≤ 127 := by scalar_tac
  constructor <;> nlinarith

private theorem loop_spec {n : Usize} (a b : Bytes n) (s : I32) (i : Usize)
    (hn : n.val ≤ 256) (hi : i.val ≤ n.val) (hs : s.val = dotPrefix a b i.val)
    (hb : -16384 * (i.val : Int) ≤ s.val ∧ s.val ≤ 16384 * (i.val : Int)) :
    dot_array_loop a b s i ⦃ r => r.val = dotPrefix a b n.val ∧
      -16384 * (n.val : Int) ≤ r.val ∧ r.val ≤ 16384 * (n.val : Int) ⦄ := by
  rw [dot_array_loop]
  split
  · step as ⟨x, hx⟩
    simp only [lift]
    step as ⟨y, hy⟩
    have h := product_bound x y
    step*
    · have ha : i.val < a.val.length := by scalar_tac
      have hb' : i.val < b.val.length := by scalar_tac
      simp only [*, dotPrefix, Finset.sum_range_succ, getElem!_pos,
        core.convert.num.FromI32I8.from_val_eq]
    · scalar_tac
  · have he : i.val = n.val := by scalar_tac
    simpa [he] using And.intro hs hb
termination_by n.val - i.val
decreasing_by scalar_tac

theorem dot_spec (a b : Bytes 256#usize) :
    dot a b ⦃ r => r.val = dotPrefix a b 256 ∧ -4194304 ≤ r.val ∧ r.val ≤ 4194304 ⦄ := by
  unfold dot dot_array
  exact loop_spec a b _ _ (by simp) (by simp) (by simp [dotPrefix]) (by simp)

theorem sub_dot_spec (a b : Bytes 8#usize) :
    dot_array a b ⦃ r => r.val = dotPrefix a b 8 ∧ |r.val| ≤ 131072 ⦄ := by
  unfold dot_array
  simp only [abs_le]
  exact loop_spec a b _ _ (by simp) (by simp) (by simp [dotPrefix]) (by simp)

end Omnipotent
