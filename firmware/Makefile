# Builds the example firmware for the emulator (RV32I, no libc, no floats).
#
#   make                 build build/hello.elf, build/fibonacci.elf, ...
#   make disasm          show the machine code of hello.elf
#   make CROSS=riscv-none-elf-    force a specific GNU toolchain prefix
#   make clean
#
# Toolchain: a GNU RISC-V cross compiler is used if one is installed
# (riscv32-unknown-elf-, riscv64-unknown-elf- or riscv-none-elf-). Otherwise
# this falls back to clang + lld, which can target RISC-V out of the box.

PROGRAMS := hello fibonacci exitcode
ELFS     := $(PROGRAMS:%=build/%.elf)

CROSS ?= $(firstword $(foreach p,riscv32-unknown-elf- riscv64-unknown-elf- riscv-none-elf-,$(if $(shell command -v $(p)gcc 2>/dev/null),$(p))))

ifeq ($(CROSS),)
  CC      := clang --target=riscv32-unknown-elf
  LDFLAGS := -fuse-ld=lld
  OBJDUMP := llvm-objdump
else
  CC      := $(CROSS)gcc
  LDFLAGS :=
  OBJDUMP := $(CROSS)objdump
endif

# -march=rv32i:  only the base integer instructions (no M, no C)
# -mabi=ilp32:   32-bit int/long/pointer, no hardware floating point
CFLAGS := -march=rv32i -mabi=ilp32 -O2 -g -Wall -Wextra \
          -ffreestanding -fno-pic -fno-stack-protector \
          -fno-asynchronous-unwind-tables -ffunction-sections -fdata-sections
LDFLAGS += -nostdlib -static -Wl,--gc-sections -T link.ld

.PHONY: all disasm clean
all: $(ELFS)

# One step: compile crt0.S and the program, then link them with link.ld.
build/%.elf: %.c uart.h crt0.S link.ld | build
	$(CC) $(CFLAGS) $(LDFLAGS) crt0.S $< -o $@

build:
	mkdir -p build

disasm: build/hello.elf
	$(OBJDUMP) -d $<

clean:
	rm -rf build
