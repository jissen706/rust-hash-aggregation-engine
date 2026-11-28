Parallel Hash Aggregation Engine

Description: This project aims to implement the group by functionality in SQL queries using parallel hash aggregation. 

The input data coems in as one vector of Record structs. A record contains the group_id and the value. We are asked to aggregate the sum of each group_id and return it as a hashmap<u32, i64>

First for our sequential aggreagation:
1) for each record: records, if record exists in the hashmap then add the value to its value if not create a new record and seed with the current value
2) at the end the hashmap will be complete

