###############################################################################
# TraceVault - OPTIONAL AWS infrastructure variables (placeholders).
#
# STRICTLY OPTIONAL and UNUSED by the free-first deploy; reserved for
# post-validation scale-out work only. All blocks stay commented out until
# the optional AWS infrastructure is deliberately designed.
###############################################################################

# variable "aws_region" {
#   description = "AWS region for the optional TraceVault infrastructure."
#   type        = string
#   default     = "us-east-1"
# }

# variable "vpc_cidr" {
#   description = "CIDR block for the optional TraceVault VPC."
#   type        = string
#   default     = "10.0.0.0/16"
# }

# variable "rds_instance_class" {
#   description = "Instance class for the optional RDS Postgres instance."
#   type        = string
#   default     = "db.t4g.micro"
# }

# variable "ecs_service_desired_count" {
#   description = "Desired task count for the optional ECS services."
#   type        = number
#   default     = 1
# }
