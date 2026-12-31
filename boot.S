/* Legacy BIOS, 96 sectors below the 64 KiB transfer boundary. */
.code16
.global _start
_start:
    cli
    xor %ax,%ax
    mov %ax,%ds
    mov %ax,%es
    mov %ax,%ss
    mov $0x7c00,%sp
    cld
    sti
    mov $packet,%si
    mov $0x42,%ah
    int $0x13
    jc disk_error
    cli
    xor %ax,%ax
    mov %ax,%ds
    mov %ax,%es
    mov $0x1000,%di
    mov $0x1800,%cx
    rep stosw
    movl $0x2003,0x1000
    movl $0x3003,0x2000
    movl $0x83,0x3000
    mov %cr4,%eax
    or $0x20,%eax
    mov %eax,%cr4
    mov $0x1000,%eax
    mov %eax,%cr3
    mov $0xc0000080,%ecx
    rdmsr
    or $0x100,%eax
    wrmsr
    lgdt gdt_ptr
    mov %cr0,%eax
    or $0x80000001,%eax
    mov %eax,%cr0
    ljmpl $8,$long_mode
disk_error:
    mov $0x11,%eax
    mov $0xf4,%dx
    outl %eax,%dx
    cli
1:  hlt
    jmp 1b
.align 8
packet:
    .byte 16,0
    .word 96,0,0x1000
    .quad 1
gdt:
    .quad 0,0x00af9a000000ffff,0x00cf92000000ffff
gdt_ptr:
    .word 23
    .long gdt
.code64
long_mode:
    mov $16,%ax
    mov %ax,%ds
    mov %ax,%ss
    mov %ax,%es
    mov $0x90000,%esp
    mov $0x10000,%eax
    call *%rax
    ud2
.org 510
.word 0xaa55
