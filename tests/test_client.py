from unittest.mock import MagicMock, patch

import pytest

from dns.client import get_subscription_id


class TestGetSubscriptionId:
    def test_returns_env_var_when_set(self):
        credential = MagicMock()
        with patch.dict("os.environ", {"AZURE_SUBSCRIPTION_ID": "test-sub-id"}):
            assert get_subscription_id(credential) == "test-sub-id"

    def test_env_var_skips_api_call(self):
        credential = MagicMock()
        with patch.dict("os.environ", {"AZURE_SUBSCRIPTION_ID": "test-sub-id"}):
            get_subscription_id(credential)
            credential.assert_not_called()

    def test_discovers_subscription_when_env_var_absent(self):
        credential = MagicMock()
        mock_sub = MagicMock()
        mock_sub.subscription_id = "discovered-sub-id"
        with patch("dns.client.SubscriptionClient") as mock_client_class:
            mock_client_class.return_value.subscriptions.list.return_value = [mock_sub]
            with patch.dict("os.environ", {}, clear=True):
                result = get_subscription_id(credential)
        assert result == "discovered-sub-id"

    def test_raises_when_no_subscriptions_found(self):
        credential = MagicMock()
        with patch("dns.client.SubscriptionClient") as mock_client_class:
            mock_client_class.return_value.subscriptions.list.return_value = []
            with patch.dict("os.environ", {}, clear=True), pytest.raises(RuntimeError, match="No subscriptions"):
                get_subscription_id(credential)

    def test_raises_when_subscription_has_no_id(self):
        with patch("dns.client.SubscriptionClient") as mock_client_class:
            mock_client_class.return_value.subscriptions.list.return_value = [MagicMock(subscription_id=None)]
            with patch.dict("os.environ", {}, clear=True), pytest.raises(RuntimeError, match="no id"):
                get_subscription_id(MagicMock())
