import Address
open Aeneas Aeneas.Std Result
namespace Omnipotent.Grouped

-- Post-decode bounds: arbitrary wire values, including overflow attempts. The
-- limit is exclusive. Acceptance requires the entire requested interval.
def resolves (valid : Prop) (lo hi : Nat) (result : Option (U64 × U64)) :=
  match result with
  | none => ¬valid
  | some (start, stop) => valid ∧ start.val = lo ∧ stop.val = hi ∧ lo < hi

theorem spans_spec (base limit : U64) (first count : U32) :
    address.spans base limit first count ⦃ out =>
      resolves (count.val > 0 ∧ base.val + 12 * (first.val + count.val) ≤ limit.val)
        (base.val + 12 * first.val) (base.val + 12 * (first.val + count.val)) out ⦄ := by
  simp only [address.spans, lift]
  step* <;> simp_all [resolves, UScalar.cast_val_eq] <;> scalar_tac

theorem frame_spec (base limit : U64) (doc docs : U32) (a b : U64) :
    address.frame base limit doc docs a b ⦃ out =>
      resolves (doc.val < docs.val ∧ a.val < b.val ∧ base.val + b.val ≤ limit.val ∧
        (doc.val = 0 → a.val = 0) ∧ (doc.val + 1 = docs.val → base.val + b.val = limit.val))
        (base.val + a.val) (base.val + b.val) out ⦄ := by
  unfold address.frame
  step* <;> simp_all [resolves] <;> scalar_tac

#print axioms Omnipotent.Grouped.spans_spec
#print axioms Omnipotent.Grouped.frame_spec
end Omnipotent.Grouped
