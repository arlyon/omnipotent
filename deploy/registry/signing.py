"""Read an existing 1Password document, verifying the publisher before signing."""
import json
import os
import subprocess

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import load_der_private_key


def op(*args):
    # Neither CLI output nor account selectors belong in publication logs.
    try:
        result = subprocess.run(['op', *args], capture_output=True, timeout=90)
    except subprocess.TimeoutExpired:
        raise RuntimeError('1Password CLI timed out; unlock and retry') from None
    return result.stdout if result.returncode == 0 else None


def signer(pin):
    document = os.environ['REGISTRY_SIGNING_DOCUMENT']
    vault = os.environ['REGISTRY_SIGNING_VAULT']
    account = os.environ.get('OP_ACCOUNT')
    if not account:
        accounts = op('account', 'list', '--format', 'json')
        if not accounts:
            raise RuntimeError('Unlock 1Password and enable CLI access')
        matches = []
        for entry in json.loads(accounts):
            selector = entry['user_uuid']
            listing = op('--account', selector, 'document', 'list', '--vault', vault, '--format', 'json')
            if listing:
                matches.extend(selector for item in json.loads(listing) if item['title'] == document)
        if len(matches) != 1:
            raise RuntimeError('Select one unlocked 1Password account with OP_ACCOUNT')
        account = matches[0]
    data = op('--account', account, 'document', 'get', document, '--vault', vault)
    if not data:
        raise RuntimeError('Signing document unavailable; check 1Password access')
    key = load_der_private_key(data, password=None)
    if not isinstance(key, Ed25519PrivateKey) or key.public_key().public_bytes_raw().hex() != pin:
        raise ValueError('Signing document does not match the pinned publisher')
    return data
