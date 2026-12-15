# mario_chat


### Overview
**Mario Chat** 


## Authentication & User Profile (`auth_service`)

### JWT Keys Setup
`auth_service` signs access tokens with `RS256` and verifies incoming Bearer tokens using PEM-encoded keys passed through `JWT_PRIVATE_KEY_PEM` and `JWT_PUBLIC_KEY_PEM` (alongside `JWT_ISSUER` and `JWT_AUDIENCE`).

Generate an RSA key pair locally (keep private keys out of version control):

```bash
mkdir -p secrets/jwt
openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out secrets/jwt/private.pem
openssl rsa -in secrets/jwt/private.pem -pubout -out secrets/jwt/public.pem

export JWT_PRIVATE_KEY_PEM="$(cat secrets/jwt/private.pem)"
export JWT_PUBLIC_KEY_PEM="$(cat secrets/jwt/public.pem)"

