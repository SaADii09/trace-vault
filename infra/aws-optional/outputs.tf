###############################################################################
# TraceVault - OPTIONAL AWS infrastructure outputs (placeholders).
#
# STRICTLY OPTIONAL and UNUSED by the free-first deploy; reserved for
# post-validation scale-out work only. All blocks stay commented out until
# the optional AWS infrastructure is deliberately designed.
###############################################################################

# output "vpc_id" {
#   description = "ID of the optional TraceVault VPC."
#   value       = aws_vpc.trace_vault.id
# }

# output "rds_endpoint" {
#   description = "Connection endpoint of the optional RDS Postgres instance."
#   value       = aws_db_instance.trace_vault.endpoint
# }

# output "alb_dns_name" {
#   description = "DNS name of the optional application load balancer."
#   value       = aws_lb.trace_vault.dns_name
# }
