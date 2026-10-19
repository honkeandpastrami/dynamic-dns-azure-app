import os

from azure.core.credentials import TokenCredential
from azure.identity import DefaultAzureCredential
from azure.mgmt.dns import DnsManagementClient
from azure.mgmt.subscription import SubscriptionClient


def get_subscription_id(credential: TokenCredential) -> str:
    sub_id = os.environ.get("AZURE_SUBSCRIPTION_ID")
    if sub_id:
        return sub_id
    sub_client = SubscriptionClient(credential)
    subs = list(sub_client.subscriptions.list())
    if not subs:
        raise RuntimeError("No subscriptions found for this identity.")
    sub_id: str | None = subs[0].subscription_id
    if not sub_id:
        raise RuntimeError("The first subscription has no id.")
    return sub_id


def create_dns_client() -> DnsManagementClient:
    credential = DefaultAzureCredential()
    subscription_id = get_subscription_id(credential)
    return DnsManagementClient(credential, subscription_id)
