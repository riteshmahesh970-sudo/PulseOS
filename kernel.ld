ENTRY(kernel_main)
SECTIONS {
  . = 0x10000;
  .text : { KEEP(*(.text.entry)) *(.text .text.*) }
  .rodata : { *(.rodata .rodata.*) }
  .data : { *(.data .data.*) *(.got .got.*) }
  .bss : { *(.bss .bss.*) *(COMMON) }
  ASSERT(kernel_main == 0x10000, "kernel entry moved")
  ASSERT(. <= 0x1be00, "kernel overlaps MiniLang image")
  /DISCARD/ : { *(.eh_frame*) *(.comment*) }
}
