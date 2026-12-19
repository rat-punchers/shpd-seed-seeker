#!/usr/bin/env bash
# Runs the v4.0.4 parity oracle.  The compiled oracle/shadow classes come
# FIRST on the classpath for the headless TextureFilm and ItemSprite stand-ins.
# Generation classes come from the unmodified official JAR.
set -euo pipefail

ORACLE_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
WORK="$ORACLE_DIR/.work"
JAR="$WORK/ShatteredPD-v4.0.4-Java.jar"
CLASSES=$("$ORACLE_DIR/build.sh")

if [[ -n "${JAVA_21_HOME:-}" ]]; then
    JAVA="$JAVA_21_HOME/bin/java"
elif [[ -n "${JAVA_HOME:-}" ]]; then
    JAVA="$JAVA_HOME/bin/java"
else
    JAVA=java
fi

case "$(uname -s 2>/dev/null || echo "${OSTYPE:-}")" in
    MINGW*|MSYS*|CYGWIN*|Windows*)
        SEP=';'
        # A Windows JVM needs native paths; MSYS does not rewrite ';'-joined lists.
        if command -v cygpath >/dev/null 2>&1; then
            CLASSES=$(cygpath -w "$CLASSES")
            JAR=$(cygpath -w "$JAR")
        fi
        ;;
    *) SEP=':' ;;
esac

exec "$JAVA" -cp "$CLASSES$SEP$JAR" \
    "${ORACLE_MAIN_CLASS:-com.shatteredpixel.shatteredpixeldungeon.ParityOracle}" "$@"
