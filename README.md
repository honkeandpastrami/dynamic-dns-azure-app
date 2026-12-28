# dynamic-dns-azure-app

A dynamic DNS service on Azure Functions. Your router or script calls it over HTTP when its IP address changes, and it
updates the A and AAAA records in your Azure DNS zone.

- [Call the API](docs/api.md)
- [Set up the Azure resources](docs/infrastructure.md)
- [Deploy a release](docs/deployment.md)
- [Monitor it](docs/monitoring.md)
