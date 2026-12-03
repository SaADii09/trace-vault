###############################################################################
# TraceVault - OPTIONAL AWS infrastructure (infra/aws-optional/main.tf)
#
# STRICTLY OPTIONAL and UNUSED by the free-first deploy (STEPS.md Step 9:
# Render + Hugging Face Spaces + Vercel + Neon + Upstash). This directory is
# reserved for POST-VALIDATION scale-out work only.
#
# Everything below is commented out on purpose: running `terraform plan` or
# `terraform apply` here must be a no-op until real AWS infrastructure is
# deliberately designed (VPC / RDS / ECS / ALB).
###############################################################################

# -----------------------------------------------------------------------------
# Networking (VPC, subnets, security groups) - reserved for post-validation.
# -----------------------------------------------------------------------------
# resource "aws_vpc" "trace_vault" {
#   cidr_block           = "10.0.0.0/16"
#   enable_dns_support   = true
#   enable_dns_hostnames = true
#   tags = { Name = "trace-vault-vpc" }
# }

# -----------------------------------------------------------------------------
# Managed Postgres (RDS) - reserved for post-validation work; Neon serves this
# role on the free-first deploy.
# -----------------------------------------------------------------------------
# resource "aws_db_instance" "trace_vault" {
#   engine            = "postgres"
#   instance_class    = "db.t4g.micro"
#   allocated_storage = 20
# }

# -----------------------------------------------------------------------------
# Compute (ECS Fargate) for services/proxy-rs and services/replay-py -
# reserved for post-validation work; Render / Hugging Face Spaces serve this
# role on the free-first deploy.
# -----------------------------------------------------------------------------
# resource "aws_ecs_cluster" "trace_vault" {
#   name = "trace-vault"
# }

# -----------------------------------------------------------------------------
# Ingress (ALB) - reserved for post-validation work; Vercel and the platform
# edges serve this role on the free-first deploy.
# -----------------------------------------------------------------------------
# resource "aws_lb" "trace_vault" {
#   name               = "trace-vault"
#   internal           = false
#   load_balancer_type = "application"
# }
