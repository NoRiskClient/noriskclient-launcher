if [ ! -e /etc/ssl/certs/ca-certificates.crt ]; then
    export LD_PRELOAD="$APPDIR/usr/lib/libnrc-system-trust.so${LD_PRELOAD:+:$LD_PRELOAD}"
fi
