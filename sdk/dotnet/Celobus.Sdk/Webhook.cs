using System.Security.Cryptography;
using System.Text;

namespace Celobus.Sdk;

/// <summary>The hash of an HMAC signature (<see cref="Webhook.VerifyHmac(HmacAlg, ReadOnlySpan{byte}, ReadOnlySpan{byte}, string?, SigEncoding, string?)"/>).</summary>
public enum HmacAlg
{
    Sha1,
    Sha256,
    Sha512,
}

/// <summary>How a signature is written: hex digits (either case) or base64 (the standard alphabet, with or without its padding).</summary>
public enum SigEncoding
{
    Hex,
    Base64,
}

/// <summary>Helpers for webhooks a raw endpoint takes.</summary>
public static class Webhook
{
    /// <summary>
    /// Whether <paramref name="signature"/> is the HMAC of <paramref name="body"/> (the request's exact bytes,
    /// <c>req.Body.Span</c>) with <paramref name="secret"/>, compared in constant time. <paramref name="prefix"/>, such
    /// as <c>sha256=</c>, must lead the signature and is stripped before comparing. A missing or malformed signature is
    /// false, never an exception:
    /// <code>
    /// Webhook.VerifyHmac(HmacAlg.Sha256, secret.Expose(), req.Body.Span, req.Header("x-hub-signature-256"), SigEncoding.Hex, "sha256=")
    /// </code>
    /// </summary>
    public static bool VerifyHmac(HmacAlg alg, ReadOnlySpan<byte> secret, ReadOnlySpan<byte> body, string? signature,
        SigEncoding encoding, string? prefix = null)
    {
        if (signature is null) return false;
        var sig = signature.Trim();
        if (!string.IsNullOrEmpty(prefix))
        {
            if (!sig.StartsWith(prefix, StringComparison.Ordinal)) return false;
            sig = sig[prefix.Length..];
        }
        if (sig.Length == 0) return false;

        byte[] given;
        if (encoding == SigEncoding.Hex)
        {
            if (sig.Length % 2 != 0) return false;
            try { given = Convert.FromHexString(sig); }
            catch (FormatException) { return false; }
        }
        else
        {
            // the standard alphabet, with or without its padding; nothing else, whitespace inside included
            var data = sig.TrimEnd('=');
            // at most the padding the data needs (none past a full group)
            if (data.Length % 4 == 1 || sig.Length - data.Length > (4 - data.Length % 4) % 4) return false;
            foreach (var c in data)
                if (!(char.IsAsciiLetterOrDigit(c) || c is '+' or '/')) return false;
            var padded = data.PadRight((data.Length + 3) / 4 * 4, '=');
            var buffer = new byte[padded.Length];
            if (!Convert.TryFromBase64String(padded, buffer, out var written)) return false;
            given = buffer[..written];
            // the canonical encoding only: no stray bits in the last symbol
            if (Convert.ToBase64String(given).TrimEnd('=') != data) return false;
        }

        Span<byte> expected = stackalloc byte[64];
        var length = alg switch
        {
            HmacAlg.Sha1 => HMACSHA1.HashData(secret, body, expected),
            HmacAlg.Sha256 => HMACSHA256.HashData(secret, body, expected),
            HmacAlg.Sha512 => HMACSHA512.HashData(secret, body, expected),
            _ => throw new ArgumentOutOfRangeException(nameof(alg), alg, "unknown HMAC hash"),
        };
        return CryptographicOperations.FixedTimeEquals(expected[..length], given);
    }

    /// <inheritdoc cref="VerifyHmac(HmacAlg, ReadOnlySpan{byte}, ReadOnlySpan{byte}, string?, SigEncoding, string?)"/>
    /// <remarks>The secret is taken as UTF-8 text, as a setting holds it.</remarks>
    public static bool VerifyHmac(HmacAlg alg, string secret, ReadOnlySpan<byte> body, string? signature,
        SigEncoding encoding, string? prefix = null) =>
        VerifyHmac(alg, Encoding.UTF8.GetBytes(secret), body, signature, encoding, prefix);
}
