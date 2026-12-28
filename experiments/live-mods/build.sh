#!/bin/bash
# Uso: JBR=<JetBrains Runtime 21> CP=<jars do Fabric Loader, do Mixin, do ASM e do Minecraft 1.21.1 em intermediary> ./build.sh
set -e
cd "$(dirname "$0")"
"$JBR/bin/javac" -nowarn -proc:none -d out/classes -cp "$CP" tri/live/*.java
cp fabric.mod.json out/classes
"$JBR/bin/jar" cfm out/tri-live.jar manifest.txt -C out/classes .
gcc -shared -fPIC -O2 -I"$JBR/include" -I"$JBR/include/linux" heap.c -o out/libheap.so
