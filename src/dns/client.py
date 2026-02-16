import os

from azure.identity import DefaultAzureCredential
from azure.mgmt.dns import DnsManagementClient
from azure.mgmt.subscription import SubscriptionClient


def get_subscription_id(credential):
    sub_id = os.environ.get("AZURE_SUBSCRIPTION_ID")
    if sub_id:
        return sub_id
    sub_client = SubscriptionClient(credential)
    subs = list(sub_client.subscriptions.list())
    if not subs:
        raise RuntimeError("No subscriptions found for this identity.")
    return subs[0].subscription_id


def create_dns_client():
    credential = DefaultAzureCredential()
    subscription_id = get_subscription_id(credential)
    return DnsManagementClient(credential, subscription_id)
