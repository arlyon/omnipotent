import TopK
open Aeneas Aeneas.Std Result omnipotent_format.bundle omnipotent_index
namespace Omnipotent.Rerank

-- Input is the retained shortlist, not all vectors in the collection. A norm
-- is a stored u32: arithmetic safety does not depend on trusting the packer.
structure Row where
  slot : U16
  id : U32
  vector : Bytes 256#usize
  norm : U32

def score (q : Bytes 256#usize) (r : Row) : Int :=
  dotPrefix q r.vector 256 * r.norm.val

def key (q : Bytes 256#usize) (r : Row) : RankKey :=
  toLex (-score q r, toLex (r.slot.val, toLex (r.id.val, (0 : Int))))

-- The portable reader multiplies then negates for ordering; the streaming
-- reader stores the negative projection and multiplies in a second pass.
theorem row_spec (q : Bytes 256#usize) (r : Row) :
    dot q r.vector ⦃ p => normalized_score p r.norm ⦃ value =>
      value.val = score q r ∧ (-p.val) * r.norm.val = -value.val ∧
      -(2^63) < -value.val ∧ -value.val < 2^63 ⦄ ⦄ := by
  refine WP.spec_mono (dot_spec q r.vector) ?_
  rintro p ⟨hp, _, _⟩
  refine WP.spec_mono (normalized_score_spec p r.norm) ?_
  rintro v ⟨hv, hlo⟩
  have hi : v.val ≤ 9223372036854775807 := by scalar_tac
  exact ⟨by rw [hv, hp]; rfl, by rw [hv, neg_mul], by omega, by omega⟩

-- Reordering by physical location before fetching cannot change the top ten
-- if both passes fetch the same row's data. The projection field stays zero.
theorem two_pass (q : Bytes 256#usize) (selected physical : List Row)
    (h : physical.Perm selected) :
    let projections := physical.map fun r => (r, -dotPrefix q r.vector 256)
    let ranks : List RankKey := projections.map fun (r, p) =>
      toLex (p * r.norm.val, toLex (r.slot.val, toLex (r.id.val, (0 : Int))))
    Shortlist.top 10 ranks = Shortlist.top 10 (selected.map (key q)) := by
  simp only [List.map_map, Function.comp_def, neg_mul]
  exact Shortlist.permuted 10 (h.map (key q))

#print axioms row_spec
#print axioms two_pass
end Omnipotent.Rerank
