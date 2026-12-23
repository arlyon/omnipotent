import Lifecycle
open Aeneas Aeneas.Std Result lifecycle
namespace Omnipotent.Cancellation

-- The abstract job states are Free, Queued, Running, Stopping, Detached,
-- Stopped and Complete. Phase 7 is invalid and cannot be allocated.
def advance : Nat → Event → Nat
  | 1, .Start => 2
  | 1, .Cancel | 1, .Stop | 6, .Cancel => 5
  | 2, .Cancel => 3
  | 2, .Release | 3, .Release => 4
  | 1, .Release | 5, .Release | 6, .Release => 0
  | 2, .Finish => 6
  | 2, .Stop | 3, .Stop | 3, .Finish => 5
  | 4, .Finish | 4, .Stop => 0
  | s, _ => s

theorem reserve_spec (w : U32) :
    reserve w ⦃ out => match out with
      | none => w.val % 8 ≠ 0 ∨ w.val / 8 = 536870911
      | some n => w.val % 8 = 0 ∧ n.val / 8 = w.val / 8 + 1 ∧ n.val % 8 = 1 ⦄ := by
  simp only [reserve, phase, generation, FREE, QUEUED]
  have max : U32.rMax = 4294967295 := by decide
  step*
  scalar_tac

theorem transition_spec (w g : U32) (e : Event) :
    transition w g e ⦃ n => n.val / 8 = w.val / 8 ∧
      (if w.val / 8 = g.val then n.val % 8 = advance (w.val % 8) e else n = w) ⦄ := by
  simp only [transition, generation, phase]
  step as ⟨id, hid⟩
  split
  · apply (WP.spec_ok _).mpr
    have ne : w.val / 8 ≠ g.val := by scalar_tac
    simp [ne]
  · have eq : w.val / 8 = g.val := by scalar_tac
    step as ⟨s, hs⟩
    have small : s = 0#u32 ∨ s = 1#u32 ∨ s = 2#u32 ∨ s = 3#u32 ∨
        s = 4#u32 ∨ s = 5#u32 ∨ s = 6#u32 ∨ s = 7#u32 := by scalar_tac
    refine WP.spec_bind (Pₘ := fun n : U32 => n.val = advance s.val e ∧ n.val < 8) ?_ ?_
    · rcases small with h | h | h | h | h | h | h | h <;> subst s <;> cases e <;>
        apply (WP.spec_ok _).mpr <;>
        simp [FREE, RUNNING, COMPLETE, STOPPING, STOPPED, DETACHED, advance]
    · rintro n ⟨hn, bound⟩
      simp only [eq, ite_true, ← hs, ← hn]
      step*
      scalar_tac

-- A trace orders the successful atomic updates of one slot. Even rejected
-- events (stuttering steps) are allowed. No fairness or delivery assumption.
inductive Trace : U32 → U32 → Prop where
  | idle (w) : Trace w w
  | submit {w s n} : Trace w s → reserve s = ok (some n) → Trace w n
  | event {w s n} (g e) : Trace w s → transition s g e = ok n → Trace w n

def Revoked (g w : U32) : Prop :=
  g.val < w.val / 8 ∨ (g.val = w.val / 8 ∧ w.val % 8 ∈ [0, 3, 4, 5])

private theorem preserved {g w n : U32} (revoked : Revoked g w) (history : Trace w n) :
    Revoked g n := by
  induction history with
  | idle => exact revoked
  | @submit s n _ h ih =>
    have spec := reserve_spec s
    rw [h] at spec
    have next : n.val / 8 = s.val / 8 + 1 := ((WP.spec_ok _).mp spec).2.1
    unfold Revoked at *
    left; omega
  | @event s n id e _ h ih =>
    have spec := transition_spec s id e
    rw [h] at spec
    obtain ⟨same, update⟩ := (WP.spec_ok _).mp spec
    split at update
    · unfold Revoked at *
      rw [same, update]
      rcases ih with later | ⟨eq, state⟩
      · exact Or.inl later
      · refine Or.inr ⟨eq, ?_⟩
        simp only [List.mem_cons, List.not_mem_nil, or_false] at state
        rcases state with h | h | h | h <;> rw [h] <;> cases e <;> decide
    · rwa [update]

-- Once cancellation or owner drop wins, no subsequent event ordering can
-- produce a runnable ticket or an acceptable reply for this generation.
theorem cancellation_spec (w g s n : U32) (e : Event) (cancel : e = .Cancel ∨ e = .Release)
    (current : w.val / 8 = g.val) (valid : w.val % 8 < 7)
    (won : transition w g e = ok s) (history : Trace s n) :
    n.val / 8 ≠ g.val ∨ (n.val % 8 ≠ 1 ∧ n.val % 8 ≠ 2 ∧ n.val % 8 ≠ 6) := by
  have spec := transition_spec w g e
  rw [won] at spec
  obtain ⟨same, update⟩ := (WP.spec_ok _).mp spec
  rw [ite_eq_left current] at update
  have revoked : Revoked g s := by
    refine Or.inr ⟨by omega, ?_⟩
    rw [update]
    generalize w.val % 8 = i at valid ⊢
    have cases : i = 0 ∨ i = 1 ∨ i = 2 ∨ i = 3 ∨ i = 4 ∨ i = 5 ∨ i = 6 := by omega
    rcases cases with h | h | h | h | h | h | h <;> subst i <;>
      rcases cancel with rfl | rfl <;> decide
  have safe := preserved revoked history
  simp [Revoked] at safe
  omega

-- A live worker keeps exclusive use until a matching Finish or Stop.
theorem workspace_spec (w g : U32) (e : Event) (busy : w.val % 8 ∈ [2, 3, 4])
    (noAck : w.val / 8 ≠ g.val ∨ (e ≠ .Finish ∧ e ≠ .Stop)) :
    transition w g e ⦃ n => n.val / 8 = w.val / 8 ∧ n.val % 8 ∈ [2, 3, 4] ∧
      (reserve n ⦃ out => out = none ⦄) ⦄ := by
  refine WP.spec_mono (transition_spec w g e) ?_
  rintro n ⟨same, update⟩
  have held : n.val % 8 ∈ [2, 3, 4] := by
    split at update
    · rename_i eq
      have notAck := noAck.resolve_left (not_not.mpr eq)
      rw [update]
      simp only [List.mem_cons, List.not_mem_nil, or_false] at busy
      rcases busy with h | h | h <;> rw [h] <;> cases e <;> simp_all [advance]
    · rwa [update]
  refine ⟨same, held, ?_⟩
  refine WP.spec_mono (reserve_spec n) ?_
  intro out post
  cases out with
  | none => rfl
  | some x =>
    have free : n.val % 8 = 0 := post.1
    simp [free] at held

#print axioms Omnipotent.Cancellation.cancellation_spec
#print axioms Omnipotent.Cancellation.workspace_spec
#print axioms Omnipotent.Cancellation.reserve_spec
#print axioms Omnipotent.Cancellation.transition_spec
end Omnipotent.Cancellation
