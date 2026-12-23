import Packing
open Aeneas Aeneas.Std Result packing
namespace Omnipotent.Chunking

-- One invocation is local to a single article. Indices denote ordered input
-- representatives, not bytes or tokens. Zero cost rejects incompatible groups.
abbrev Range := Nat × Nat
abbrev Cost := Nat → Nat → Nat
variable {S E : Type} {g : Groups S E} {view : S → List Range} {cost : Cost} {n : Usize}

structure Adapter (g : Groups S E) (view : S → List Range) (cost : Cost) (n : Usize) : Prop where
  measure : ∀ s (a b : Usize), a.val < b.val → b.val ≤ n.val → b.val ≤ a.val + 8 →
    g.measure s a b ⦃ r t => view t = view s ∧ match r with
      | .Ok v => v.val = cost a.val b.val ∧ (b.val = a.val + 1 → 0 < v.val ∧ v.val ≤ 384)
      | .Err _ => True ⦄
  emit : ∀ s (a b : Usize), a.val < b.val → b.val ≤ n.val → b.val ≤ a.val + 8 →
    g.emit s a b ⦃ t => view t = view s ++ [(a.val,b.val)] ⦄

def Valid (cost : Cost) (a b : Nat) :=
  a < b ∧ b ≤ a + 8 ∧ (0 < cost a b ∧ cost a b ≤ 384) ∧
  ∀ j, a + 1 < j → j ≤ b → cost a (j-1) < 128 ∧ 0 < cost a j ∧ cost a j ≤ 256 ∧
    (cost a j ≤ 128 ∨ cost a (j-1) < 64)

def Ended (view : S → List Range) (cost : Cost) (n a : Usize) (s : S)
    (r : core.result.Result Usize E) (t : S) :=
  view t = view s ∧ match r with
  | .Ok b => b.val ≤ n.val ∧ Valid cost a.val b.val
  | .Err _ => True

private theorem extend (h : Adapter g view cost n) (s : S) (a b cur : Usize)
    (okb : Valid cost a.val b.val) (bound : b.val ≤ n.val) (hc : cur.val = cost a.val b.val) :
    group_end_loop g a n s b cur ⦃ r t => Ended view cost n a s r t ⦄ := by
  have lt := okb.1
  have good := okb.2.2
  rw [group_end_loop]
  split
  · step as ⟨d,hd⟩
    split
    · split
      · step as ⟨j,hj⟩
        refine WP.spec_bind (h.measure s a j (by omega) (by scalar_tac) (by scalar_tac)) ?_
        rintro ⟨r,t⟩ post
        simp only [WP.uncurry'_pair] at post
        obtain ⟨same,measured⟩ := post
        cases r with
        | Err e => step*; simp_all [Ended]
        | Ok v =>
          step as ⟨cf,hcf⟩
          rw [hcf]
          dsimp only [lift] at *
          obtain ⟨hv,_⟩ := measured
          have recur (positive : 0 < v.val) (small : v.val ≤ 256) (under : cur.val < 128)
              (target : v.val ≤ 128 ∨ cur.val < 64) :
              group_end_loop g a n t j v ⦃ r u => Ended view cost n a s r u ⦄ := by
            have valid : Valid cost a.val j.val := by
              refine ⟨by omega, by scalar_tac, by omega, ?_⟩
              intro k hmin hmax
              by_cases eq : k = j.val
              · subst k
                rw [show j.val - 1 = b.val by omega, ← hc, ← hv]
                exact ⟨under,positive,small,target⟩
              · exact good.2 k hmin (by omega)
            simpa only [Ended, same] using extend h t a j v valid (by scalar_tac) hv
          split_ifs <;> first | apply recur <;> scalar_tac | simp [Ended, same, bound, okb]
      · simp [Ended, bound, okb]
    · simp [Ended, bound, okb]
  · simp [Ended, bound, okb]
termination_by n.val - b.val
decreasing_by scalar_tac

private theorem next (h : Adapter g view cost n) (s : S) (a : Usize) (lt : a.val < n.val) :
    group_end g a n s ⦃ r t => Ended view cost n a s r t ⦄ := by
  unfold group_end
  step as ⟨b,hb⟩
  refine WP.spec_bind (h.measure s a b (by omega) (by omega) (by omega)) ?_
  rintro ⟨r,t⟩ post
  simp only [WP.uncurry'_pair] at post
  cases r with
  | Err e => step*; simp_all [Ended]
  | Ok v =>
    step as ⟨cf,hcf⟩
    rw [hcf]
    obtain ⟨same,hv,limit⟩ := post
    have valid : Valid cost a.val b.val := by
      refine ⟨by omega, by omega, ?_, ?_⟩
      · rw [← hv]; exact limit hb
      · intro j lo hi; omega
    simpa only [Ended, same] using extend h t a b v valid (by omega) hv

def indices (p : Range) := List.range' p.1 (p.2 - p.1)

def Covers (cost : Cost) (start stop : Nat) (groups : List Range) :=
  groups.flatMap indices = List.range' start (stop - start) ∧
  ∀ p ∈ groups, Valid cost p.1 p.2 ∧ p.2 ≤ stop

private theorem drive (h : Adapter g view cost n) (s : S) (a : Usize) (bound : a.val ≤ n.val) :
    pack_loop g n s a ⦃ r t => match r with
      | .Ok _ => ∃ groups, view t = view s ++ groups ∧ Covers cost a.val n.val groups
      | .Err _ => True ⦄ := by
  rw [pack_loop]
  split
  · refine WP.spec_bind (next h s a (by scalar_tac)) ?_
    rintro ⟨r,t⟩ post
    simp only [WP.uncurry'_pair, Ended] at post
    cases r with
    | Err e => step*
    | Ok b =>
      obtain ⟨same,le,valid⟩ := post
      have lt := valid.1
      step as ⟨cf,hcf⟩
      rw [hcf]
      refine WP.spec_bind (h.emit t a b lt le valid.2.1) ?_
      intro u emitted
      refine WP.spec_mono (drive h u b le) ?_
      rintro ⟨res,out⟩ result
      cases res with
      | Err _ => trivial
      | Ok _ =>
        obtain ⟨rest,eq,covered,all⟩ := result
        refine ⟨(a.val,b.val)::rest, by simp [eq, emitted, same], ?_, ?_⟩
        · have split := List.range'_append (s := a.val) (m := b.val - a.val) (n := n.val - b.val) (step := 1)
          simp only [Nat.one_mul, show a.val + (b.val - a.val) = b.val by omega,
            show b.val - a.val + (n.val - b.val) = n.val - a.val by omega] at split
          simpa only [List.flatMap_cons, covered, indices] using split
        · intro p hp
          rcases List.mem_cons.mp hp with rfl | mem
          · exact ⟨valid,le⟩
          · exact all p mem
  · have eq : n.val = a.val := by scalar_tac
    simp [Covers, eq]
termination_by n.val - a.val
decreasing_by omega

-- On success the extracted Rust loops partition the entire article-local stream
-- exactly once, in order. Errors are propagated, not successful partial packs.
theorem pack_spec (h : Adapter g view cost n) (s : S) (empty : view s = []) :
    pack g n s ⦃ r t => match r with
      | .Ok _ => Covers cost 0 n.val (view t)
      | .Err _ => True ⦄ := by
  refine WP.spec_mono (drive h s 0#usize (by scalar_tac)) ?_
  rintro ⟨r,t⟩ post
  cases r <;> simp_all

#print axioms Omnipotent.Chunking.pack_spec
end Omnipotent.Chunking
