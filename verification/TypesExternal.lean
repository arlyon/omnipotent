module
public import Aeneas
@[expose] public section

-- A borrowed little-endian word denotes its decoded numeric value.
abbrev zerocopy.byteorder.U32 (_ : Type) := Aeneas.Std.U32
abbrev zerocopy.byteorder.U64 (_ : Type) := Aeneas.Std.U64
