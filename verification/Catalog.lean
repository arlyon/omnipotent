import Scoring
import Rerank

open Aeneas.Std
namespace Omnipotent.Catalog

-- Positions in the logical lists, never disk addresses, determine identity.
structure Passage where
  article : U32
  node : U32
  start : U32
  stop : U32

structure Row where
  code : Code
  vector : Query
  norm : U32
  passage : Passage

structure Cluster where
  center : Query
  norm : U32
  rows : List Row

structure Bundle where
  tag : Fin 8 → U8
  centerBits : Fin 15
  bookBits : Fin 15
  books : Books
  clusters : List Cluster
  articles : List (List U8)

-- Removing a bundle leaves a hole; other slots keep their tie-break keys.
abbrev Library := List (Option Bundle)

def Compatible (lib : Library) : Prop :=
  ∀ a b, some a ∈ lib → some b ∈ lib → a.tag = b.tag

structure Limits where
  roots : Nat
  leaves : Nat
  scanBytes : Nat
  shortlist : Nat

-- Block size and RAM are execution parameters, not relevance parameters.
def Limits.Valid (p : Limits) : Prop :=
  0 < p.roots ∧ 1 ≤ p.leaves ∧ p.leaves ≤ 1024 ∧ 32 ≤ p.scanBytes ∧
  10 ≤ p.shortlist ∧ p.shortlist ≤ 256

def key (score : Int) (slot id : Nat) : RankKey :=
  toLex (-score, toLex (slot, toLex (id, (0 : Int))))

-- Carry the logical object through the sort, without making it a tie-breaker.
def select {α : Type} (k : Nat) (rank : α → RankKey) (xs : List α) : List α :=
  (xs.insertionSort (fun a b => rank a ≤ rank b)).take k

theorem select_keys {α : Type} (k : Nat) (rank : α → RankKey) (xs : List α) :
    (select k rank xs).map rank = Shortlist.top k (xs.map rank) := by
  unfold select Shortlist.top
  rw [List.map_take]
  congr 1
  exact List.map_insertionSort _ _ rank xs (by intros; rfl)

-- A root groups eight consecutive logical clusters, including empty ones.
-- Rust signed division truncates toward zero here, unlike LUT rounding.
def rootScore (q : Query) (group : List Cluster) : Int :=
  let sum := fun i : Nat => (group.map fun c => c.center.val[i]!.val).sum
  let peak := max 1 ((Finset.range 256).sup fun i => (sum i).natAbs)
  let v := fun i => (sum i * 127).tdiv peak
  let squared := ∑ i ∈ Finset.range 256, (v i).natAbs ^ 2
  (∑ i ∈ Finset.range 256, q.val[i]!.val * v i) * (Nat.sqrt (2^60 / squared) : Nat)

structure Root where
  slot : Nat
  bundle : Bundle
  id : Nat
  group : List Cluster

def slotRoots (entry : Option Bundle × Nat) : List Root :=
  match entry.1 with
  | none => []
  | some b => (List.range ((b.clusters.length + 7) / 8)).map fun i =>
      ⟨entry.2, b, i, (b.clusters.drop (8*i)).take 8⟩

def roots (lib : Library) : List Root := lib.zipIdx.flatMap slotRoots

def rootKey (q : Query) (r : Root) := key (rootScore q r.group) r.slot r.id

structure Leaf where
  slot : Nat
  bundle : Bundle
  id : Nat
  cluster : Cluster

def children (r : Root) : List Leaf :=
  r.group.zipIdx.filterMap fun (c, j) =>
    if c.rows.isEmpty then none else some ⟨r.slot, r.bundle, r.id * 8 + j, c⟩

def leafKey (q : Query) (l : Leaf) :=
  key (dotPrefix q l.cluster.center 256 * l.cluster.norm.val) l.slot l.id

def chosenRoots (lib : Library) (q : Query) (p : Limits) :=
  select p.roots (rootKey q) (roots lib)

def route (lib : Library) (q : Query) (p : Limits) : List Leaf :=
  select p.leaves (leafKey q) ((chosenRoots lib q p).flatMap children)

-- Independent integer PQ reference: derive the scale from all exact entries,
-- then round only the 32 entries selected by the code, not their sum.
def rawStep (q : Query) (books : Books) : Int :=
  let peak := (Finset.range 32).sup fun i =>
    (Finset.range 256).sup fun j => (exactEntry q books i j).natAbs
  ↑(max 1 ((peak + 126) / 127))

def pqScore (q : Query) (l : Leaf) (code : Code) : Int :=
  let entry := exactEntry q l.bundle.books
  let step := rawStep q l.bundle.books
  let total := ∑ i ∈ Finset.range 32, (entry i (column code i).val + step / 2) / step
  dotPrefix q l.cluster.center 256 * 2^(14 - l.bundle.centerBits.val) +
    total * step * 2^(14 - l.bundle.bookBits.val)

structure Candidate where
  leaf : Leaf
  id : Nat
  row : Row

def expand (l : Leaf) : List Candidate :=
  let first := ((l.bundle.clusters.take l.id).map fun c => c.rows.length).sum
  l.cluster.rows.zipIdx.map fun (r, i) => ⟨l, first + i, r⟩

def budgeted {α : Type} (bytes : Nat) (groups : List (List α)) :=
  groups.flatten.take (bytes / 32)

def shortlist (lib : Library) (q : Query) (p : Limits) : List Candidate :=
  let requested := budgeted p.scanBytes ((route lib q p).map expand)
  select p.shortlist (fun c => key (pqScore q c.leaf c.row.code) c.leaf.slot c.id) requested

def search (lib : Library) (q : Query) (p : Limits) : List RankKey :=
  Shortlist.top 10 ((shortlist lib q p).map fun c =>
    key (dotPrefix q c.row.vector 256 * c.row.norm.val) c.leaf.slot c.id)

theorem prefix_budget {α : Type} (bytes : Nat) (groups : List (List α)) :
    (budgeted bytes groups).length * 32 ≤ bytes := by
  rw [budgeted, List.length_take]; omega

-- Snapshots can place a slot in multiple runs, in logical stream order.
-- Extents are half-open ranges of whole logical blocks, not NAND addresses.
structure Extent where
  start : Nat
  stop : Nat

def Extent.contains (e : Extent) (i : Nat) := e.start ≤ i ∧ i < e.stop

structure Snapshot where
  capacity : Nat
  blockSize : Nat
  blocks : Nat → List U8
  runs : Nat → List Extent
  length : Nat → Nat

def Snapshot.owns (s : Snapshot) (slot i : Nat) := ∃ e ∈ s.runs slot, e.contains i

def Snapshot.bytes (s : Snapshot) (slot : Nat) :=
  ((s.runs slot).flatMap fun e =>
    (List.range' e.start (e.stop - e.start)).flatMap s.blocks).take (s.length slot)

structure Allocated (s : Snapshot) : Prop where
  positive : 0 < s.blockSize
  width : ∀ i, i < s.capacity → (s.blocks i).length = s.blockSize
  bounds : ∀ slot e, e ∈ s.runs slot → e.start < e.stop ∧ e.stop ≤ s.capacity
  fits : ∀ slot, s.length slot ≤ ((s.runs slot).map fun e => e.stop - e.start).sum * s.blockSize
  exclusive : ∀ a b i, s.owns a i → s.owns b i → a = b

-- The format-specific relation must be supplied by the wire proof, not by I/O.
structure Represents (format : List U8 → Bundle → Prop) (s : Snapshot) (lib : Library) : Prop where
  allocated : Allocated s
  compatible : Compatible lib
  contents : ∀ slot b, lib[slot]? = some (some b) → format (s.bytes slot) b
  absent : ∀ slot, lib[slot]?.join = none → s.runs slot = []

-- Relocation of other slots (including allocation from free space) may change
-- both the directory and card contents. Only this slot's mapping must persist.
theorem isolation (s t : Snapshot) (a : Nat) (runs : t.runs a = s.runs a)
    (len : t.length a = s.length a) (same : ∀ i, s.owns a i → t.blocks i = s.blocks i) :
    t.bytes a = s.bytes a := by
  unfold Snapshot.bytes
  rw [runs, len]
  apply congrArg (List.take (s.length a))
  apply List.flatMap_congr
  intro e he
  apply List.flatMap_congr
  intro i hi
  rw [List.mem_range'] at hi
  exact same i ⟨e, he, by unfold Extent.contains; omega⟩

theorem other_owner (s : Snapshot) (h : Allocated s) (a b : Nat) (diff : a ≠ b)
    (write : Nat → List U8) (unchanged : ∀ i, ¬ s.owns b i → write i = s.blocks i) :
    ({s with blocks := write} : Snapshot).bytes a = s.bytes a := by
  apply isolation s {s with blocks := write} a rfl rfl
  exact fun i ha => unchanged i (fun hb => diff (h.exclusive a b i ha hb))

-- Tied rows use slot then row. Budget truncation precedes physical ordering.
example : select 2 (fun x : Nat × Nat => key 7 x.1 x.2) [(3,0),(1,9),(1,2)] = [(1,2),(1,9)] := by decide
example : budgeted 95 [[9], [], [4,5], [1]] = [9,4] := by decide
example : budgeted 31 [[1]] = [] := by decide

-- Run order need not be sector order. Last-block padding is not file data.
example : (Snapshot.mk 4 2 (fun i => if i = 3 then [7#u8, 8#u8] else [4#u8, 5#u8])
    (fun _ => [⟨3,4⟩, ⟨0,1⟩]) (fun _ => 3)).bytes 0 = [7#u8, 8#u8, 4#u8] := by rfl

#print axioms other_owner
#print axioms select_keys
#print axioms prefix_budget
#print axioms isolation
end Omnipotent.Catalog
