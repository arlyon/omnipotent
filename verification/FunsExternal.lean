module
public import OmnipotentFormat.Types
@[expose] public section
open Aeneas Aeneas.Std Result

-- Trusted contracts of Rust's integer square root and lossless widening.
def core.num.U64.isqrt (x : Std.U64) : Result Std.U64 :=
  ok (UScalar.ofNatCore x.val.sqrt (lt_of_le_of_lt (Nat.sqrt_le_self _) x.bv.isLt))

def I64.Insts.CoreConvertFromU32.from (x : Std.U32) : Result Std.I64 :=
  ok (UScalar.hcast .I64 x)

-- Restrict the division model to the positive denominators used by LUTs.
-- Outside that domain the model fails rather than establishing a result.
def core.num.I32.div_euclid (x y : Std.I32) : Result Std.I32 :=
  if 0 < y.val then IScalar.tryMk .I32 (x.val / y.val) else fail .undef

def core.num.I32.abs (x : Std.I32) : Result Std.I32 :=
  IScalar.tryMk .I32 |x.val|

namespace omnipotent_format.bundle
noncomputable section
open scoped Classical

-- A zerocopy view is specified by its exact byte image, never by the
-- enclosing parser's offsets, validation or choice of column.
abbrev Read (α : Type) := Result (core.result.Result α record.RecordError)

def viewBytes {α : Type} (encode : α → List U8) (bytes : List U8) : Read α :=
  if h : ∃ x, encode x = bytes then ok (.Ok h.choose) else ok (.Err .Size)

def viewSlice {α : Type} (encode : α → List U8) (bytes : Slice U8) : Read (Slice α) :=
  viewBytes (fun xs : Slice α => xs.val.flatMap encode) bytes.val

def headerImage (h : Header) : List U8 :=
  h.magic.val ++ h.clusters.val ++ h.articles.val ++ h.model.val ++ h.quantizer.val ++
    [h.center_bits, h.book_bits, h.article_offset_bytes, h.reserved]

def read_header (bs : Slice U8) := viewBytes headerImage (bs.val.take 32)
def read_book := fun bs : Slice U8 => viewBytes (fun book : Std.Array (Std.Array (Std.Array I8 8#usize) 256#usize) 32#usize =>
  book.val.flatMap fun table => table.val.flatMap fun row => row.val.map (fun i => (⟨i.bv⟩ : U8))) bs.val
def read_words := viewSlice (fun x : U32 => (core.num.U32.to_le_bytes x).val)
def read_offsets := viewSlice (fun x : U64 => (core.num.U64.to_le_bytes x).val)
def read_vectors := viewSlice (fun v : Std.Array I8 256#usize => v.val.map (fun i => ⟨i.bv⟩))
def read_codes := viewSlice (fun c : Std.Array U8 32#usize => c.val)
def read_passages := viewSlice (fun p : package.PassageRef =>
  [p.resource,p.node,p.start,p.end].flatMap (fun x => (core.num.U32.to_le_bytes x).val))

def zero_padding (bytes : Slice U8) : Result Bool := ok (bytes.val.all (· == 0#u8))

-- Specializations of the boundary validator at the little-endian adapter.
def lastBoundary (empty : Bool) (prev : Nat) : List Nat → Option Nat
  | [] => some prev
  | x::xs => if prev < x ∨ (empty = true ∧ prev = x) then lastBoundary empty x xs else none

def tableEnd {ty : UScalarTy} (empty : Bool) (table : Slice (UScalar ty)) : Read (UScalar ty) :=
  match table.val.map UScalar.val with
  | 0::xs => match lastBoundary empty 0 xs with
    | some n => ok (.Ok ⟨BitVec.ofNat _ n⟩)
    | none => ok (.Err .Invalid)
  | _ => ok (.Err .Invalid)

def row_count := @tableEnd .U32 true
def arena_size := @tableEnd .U64 false
end
end omnipotent_format.bundle
