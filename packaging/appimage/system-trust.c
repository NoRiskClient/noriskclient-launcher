#include <dlfcn.h>
#include <stddef.h>
#include <unistd.h>

#define GNUTLS_X509_FMT_PEM 1
#define GNUTLS_E_UNIMPLEMENTED_FEATURE (-1250)

typedef int (*add_trust_file_fn)(void *list, const char *ca_file, const char *crl_file,
                                 int format, unsigned int flags, unsigned int verify_flags);

static const char *const BUNDLES[] = {
    "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/ca-bundle.pem",
    "/var/lib/ca-certificates/ca-bundle.pem",
    "/etc/ssl/cert.pem",
};

int gnutls_x509_trust_list_add_system_trust(void *list, unsigned int flags, unsigned int verify_flags) {
    void *gnutls = dlopen("libgnutls.so.30", RTLD_LAZY | RTLD_NOLOAD);
    if (!gnutls) return GNUTLS_E_UNIMPLEMENTED_FEATURE;
    add_trust_file_fn add_trust_file = (add_trust_file_fn)dlsym(gnutls, "gnutls_x509_trust_list_add_trust_file");
    int result = GNUTLS_E_UNIMPLEMENTED_FEATURE;
    for (size_t i = 0; add_trust_file && result <= 0 && i < sizeof BUNDLES / sizeof *BUNDLES; i++) {
        if (access(BUNDLES[i], R_OK) == 0)
            result = add_trust_file(list, BUNDLES[i], NULL, GNUTLS_X509_FMT_PEM, flags, verify_flags);
    }
    dlclose(gnutls);
    return result;
}
