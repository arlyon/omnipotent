import Delegate
open Aeneas Aeneas.Std Result
namespace Omnipotent.Delegation

-- A host supplies the query-free raw path. The empty base represents a
-- root subtree. There is no decoding or filesystem lookup in this decision.
def Owns (p b : Slice U8) (tree : Bool) : Prop :=
  b.length ≤ p.length ∧ (∀ j < b.length, p.val[j]! = b.val[j]!) ∧
  (b.length = p.length ∨ (tree = true ∧ p.val[b.length]! = 47#u8))

def Contract (p b : Slice U8) (tree strip : Bool) (out : Option Usize) : Prop :=
  match out with
  | none => ¬ Owns p b tree
  | some n => Owns p b tree ∧ n.val = (if strip then b.length else 0) ∧ n.val ≤ p.length

private theorem scan (p b : Slice U8) (tree strip : Bool) (i : Usize)
    (fit : b.length ≤ p.length) (le : i.val ≤ b.length)
    (prior : ∀ j < i.val, p.val[j]! = b.val[j]!) :
    delegate.decide_loop p b tree strip i ⦃ out => Contract p b tree strip out ⦄ := by
  rw [delegate.decide_loop]
  split
  · have lt : i.val < b.length := by scalar_tac
    step as ⟨x, hx⟩
    step as ⟨y, hy⟩
    have px : p.val[i.val]! = x := by
      rw [getElem!_pos p.val _ (show i.val < p.length by omega), hx]
    have by' : b.val[i.val]! = y := by rw [getElem!_pos b.val _ lt, hy]
    split
    · apply (WP.spec_ok _).mpr
      intro owned
      have := owned.2.1 i.val lt
      simp_all
    · step as ⟨next, hn⟩
      apply scan p b tree strip next fit (by omega)
      intro j hj
      by_cases eq : j = i.val
      · rw [eq, px, by']
        by_contra ne
        simp_all only [bne_iff_ne, not_not]
      · exact prior j (by omega)
  · have eq : i.val = b.length := by scalar_tac
    have allEq : ∀ j < b.length, p.val[j]! = b.val[j]! := by rwa [← eq]
    simp only
    split
    · have lt : i.val < p.length := by scalar_tac
      split
      · step as ⟨x, hx⟩
        have px : p.val[b.length]! = x := by
          rw [← eq, getElem!_pos p.val _ lt, hx]
        have ne : b.length ≠ p.length := by omega
        split <;> cases strip <;> simp_all [Contract, Owns, Slice.length] <;>
          exact UScalar.eq_of_val_eq (by assumption)
      · simp_all [Contract, Owns, Slice.length]
    · have same : b.length = p.length := by scalar_tac
      cases strip <;> simp_all [Contract, Owns, Slice.length]
termination_by b.length - i.val
decreasing_by scalar_tac

theorem decide_spec (p b : Slice U8) (tree strip : Bool) :
    delegate.decide p b tree strip ⦃ out => Contract p b tree strip out ⦄ := by
  simp only [delegate.decide]
  split
  · have h : p.length < b.length := by scalar_tac
    simp [Contract, Owns, Nat.not_le.mpr h]
  · exact scan p b tree strip 0#usize (by scalar_tac) (by simp) (by simp)

-- None is precisely the no-effect branch. A hit must belong to the first
-- owning rule; its suffix offset cannot exceed the supplied path length.
open delegate

def First (p : Slice U8) (out : Option Usize) : List Route → Prop
  | [] => out = none
  | r :: rs =>
    (Owns p r.base r.subtree ∧ ∃ n, out = some n ∧
      n.val = (if r.strip then r.base.length else 0) ∧ n.val ≤ p.length) ∨
    (¬ Owns p r.base r.subtree ∧ First p out rs)

private theorem walk (rs : Slice Route) (p : Slice U8) :
    select_loop Route.Insts.DelegateRule rs p ⦃ out => First p out rs.val ⦄ := by
  rw [select_loop]
  step as ⟨empty, he⟩
  split
  · have nil : rs.val = [] := by simp_all [Slice.length]
    simp [nil, First]
  · have pos : 0 < rs.length := by scalar_tac
    step as ⟨r, hr⟩
    have cons : rs.val = r :: rs.val.drop 1 := by
      rw [hr]
      exact List.drop_eq_getElem_cons (i := 0) (l := rs.val) pos
    refine WP.spec_bind (decide_spec p r.base r.subtree r.strip) ?_
    intro out ok
    cases out with
    | none =>
      step as ⟨tail, ht, size⟩
      refine WP.spec_mono (walk tail p) ?_
      intro result post
      rw [cons, First]
      exact Or.inr ⟨ok, by simpa only [ht] using post⟩
    | some n =>
      apply (WP.spec_ok _).mpr
      rw [cons, First]
      exact Or.inl ⟨ok.1, n, rfl, ok.2⟩
termination_by rs.length
decreasing_by
  clear cons
  scalar_tac

theorem select_spec (rs : Slice Route) (p : Slice U8) :
    delegate.select Route.Insts.DelegateRule rs p ⦃ out => First p out rs.val ⦄ :=
  walk rs p

-- A conforming driver interprets only Some as an operation. Its state can
-- include the unread body, store, job queue and emitted bytes. No properties
-- of the handler for owned requests are needed to establish isolation.
theorem unhandled_inert (rs : Slice Route) (p : Slice U8)
    (outside : ∀ r ∈ rs.val, ¬ Owns p r.base r.subtree)
    {S : Type} (initial : S) (serve : Usize → S → S) :
    delegate.select Route.Insts.DelegateRule rs p ⦃ out =>
      out = none ∧ out.elim initial (fun n => serve n initial) = initial ⦄ := by
  refine WP.spec_mono (select_spec rs p) ?_
  intro out first
  have noMatch : ∀ rules : List Route, First p out rules →
      (∀ r ∈ rules, ¬ Owns p r.base r.subtree) → out = none := by
    intro rules
    induction rules with
    | nil => exact fun h _ => h
    | cons r tail ih =>
      intro h miss
      rcases h with ⟨owned, _⟩ | ⟨_, rest⟩
      · exact False.elim (miss r (by simp) owned)
      · exact ih rest (fun a ha => miss a (by simp [ha]))
  rw [noMatch rs.val first outside]
  exact ⟨rfl, rfl⟩

#print axioms Omnipotent.Delegation.unhandled_inert
#print axioms Omnipotent.Delegation.select_spec
#print axioms Omnipotent.Delegation.decide_spec
end Omnipotent.Delegation
