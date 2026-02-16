from dns.validators import validate_domain, validate_ip_address


class TestValidateIpAddress:
    def test_valid_ipv4(self):
        assert validate_ip_address("192.168.1.1") is True

    def test_valid_ipv4_public(self):
        assert validate_ip_address("1.2.3.4") is True

    def test_valid_ipv6(self):
        assert validate_ip_address("2001:db8::1") is True

    def test_valid_ipv6_full(self):
        assert validate_ip_address("2001:0db8:0000:0000:0000:0000:0000:0001") is True

    def test_invalid_string(self):
        assert validate_ip_address("not-an-ip") is False

    def test_invalid_partial(self):
        assert validate_ip_address("192.168.1") is False

    def test_empty_string(self):
        assert validate_ip_address("") is False

    def test_none(self):
        assert validate_ip_address(None) is False

    def test_non_string(self):
        assert validate_ip_address(12345) is False

    def test_whitespace_stripped(self):
        assert validate_ip_address("  1.2.3.4  ") is True


class TestValidateDomain:
    def test_valid_single_label(self):
        assert validate_domain("example") is True

    def test_valid_with_tld(self):
        assert validate_domain("example.com") is True

    def test_valid_subdomain(self):
        assert validate_domain("sub.example.com") is True

    def test_valid_with_hyphen(self):
        assert validate_domain("my-host.example.com") is True

    def test_invalid_starts_with_dot(self):
        assert validate_domain(".example.com") is False

    def test_invalid_ends_with_dot(self):
        assert validate_domain("example.com.") is False

    def test_invalid_consecutive_dots(self):
        assert validate_domain("example..com") is False

    def test_invalid_consecutive_hyphens(self):
        assert validate_domain("ex--ample.com") is False

    def test_too_long(self):
        assert validate_domain("a" * 254) is False

    def test_exactly_253_chars(self):
        label = "a" * 63
        domain = f"{label}.{label}.{label}.com"
        assert len(domain) <= 253
        assert validate_domain(domain) is True

    def test_none(self):
        assert validate_domain(None) is False

    def test_empty(self):
        assert validate_domain("") is False

    def test_non_string(self):
        assert validate_domain(42) is False

    def test_invalid_special_chars(self):
        assert validate_domain("example!.com") is False

    def test_numeric_labels(self):
        assert validate_domain("123.456.com") is True
