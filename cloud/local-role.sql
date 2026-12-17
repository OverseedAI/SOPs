\getenv password SOPS_DB_PASSWORD
CREATE ROLE sops_service LOGIN PASSWORD :'password';
